/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#include "miludeercloudactions.h"

#include <KPluginFactory>

#include <QDir>
#include <QFileInfo>
#include <QIcon>
#include <QLocalSocket>
#include <QMenu>
#include <QUrl>
#include <QWidget>

#include <unistd.h>

K_PLUGIN_CLASS_WITH_JSON(MiluDeerCloudActionsPlugin, "miludeercloudactions.json")

namespace
{
constexpr int kQuickProbeTimeoutMs = 120;
constexpr int kActionTimeoutMs = 15000;
}

MiluDeerCloudActionsPlugin::MiluDeerCloudActionsPlugin(QObject *parent, const QVariantList &args)
    : KAbstractFileItemActionPlugin(parent)
{
    Q_UNUSED(args);
}

QString MiluDeerCloudActionsPlugin::resolveSocketPath()
{
    const QString overridePath = qEnvironmentVariable("MILU_DEER_STATUS_SOCKET").trimmed();
    if (!overridePath.isEmpty()) {
        return overridePath;
    }

    const QString runtimeDir = qEnvironmentVariable("XDG_RUNTIME_DIR").trimmed();
    if (!runtimeDir.isEmpty()) {
        return QDir(runtimeDir).filePath(QStringLiteral("milu-deer/file-status.sock"));
    }

    return QDir::temp().filePath(
        QStringLiteral("milu-deer-%1/file-status.sock").arg(static_cast<qulonglong>(::getuid())));
}

bool MiluDeerCloudActionsPlugin::isCloudManagedPath(const QString &absPath)
{
    const QString sockPath = resolveSocketPath();
    if (!QFileInfo::exists(sockPath)) {
        return false;
    }

    QLocalSocket socket;
    socket.connectToServer(sockPath);
    if (!socket.waitForConnected(kQuickProbeTimeoutMs)) {
        return false;
    }

    const QByteArray query = QStringLiteral("IS_CLOUD_PATH:%1\n").arg(absPath).toUtf8();
    socket.write(query);
    socket.flush();

    QByteArray buffer;
    while (socket.waitForReadyRead(kQuickProbeTimeoutMs)) {
        buffer.append(socket.readAll());
        while (true) {
            const int nl = buffer.indexOf('\n');
            if (nl < 0) {
                break;
            }
            const QString line = QString::fromUtf8(buffer.left(nl)).trimmed();
            buffer.remove(0, nl + 1);
            if (line.startsWith(QLatin1String("CLOUD_PATH:1:"))) {
                return true;
            }
            if (line.startsWith(QLatin1String("CLOUD_PATH:0:"))) {
                return false;
            }
        }
    }
    return false;
}

void MiluDeerCloudActionsPlugin::dispatchCloudAction(const QString &actionCode,
                                                     const QStringList &paths)
{
    const QString sockPath = resolveSocketPath();
    if (!QFileInfo::exists(sockPath)) {
        Q_EMIT error(QStringLiteral("Milu Deer 服务未运行，无法执行按需同步操作。"));
        return;
    }

    for (const QString &path : paths) {
        QLocalSocket socket;
        socket.connectToServer(sockPath);
        if (!socket.waitForConnected(1000)) {
            Q_EMIT error(QStringLiteral("无法连接到 Milu Deer 状态服务。"));
            return;
        }

        const QByteArray cmd =
            QStringLiteral("ACTION_%1:%2\n").arg(actionCode, path).toUtf8();
        socket.write(cmd);
        socket.flush();

        QByteArray buffer;
        bool done = false;
        while (!done && socket.waitForReadyRead(kActionTimeoutMs)) {
            buffer.append(socket.readAll());
            while (true) {
                const int nl = buffer.indexOf('\n');
                if (nl < 0) {
                    break;
                }
                const QString line = QString::fromUtf8(buffer.left(nl)).trimmed();
                buffer.remove(0, nl + 1);
                if (line.startsWith(QLatin1String("ACTION_OK:"))) {
                    done = true;
                    break;
                }
                if (line.startsWith(QLatin1String("ACTION_ERR:"))) {
                    const int secondColon = line.indexOf(QLatin1Char(':'), 11);
                    const QString msg = secondColon > 11 ? line.mid(secondColon + 1) : line;
                    Q_EMIT error(msg);
                    done = true;
                    break;
                }
            }
        }
    }
}

QList<QAction *> MiluDeerCloudActionsPlugin::actions(const KFileItemListProperties &fileItemInfos,
                                                     QWidget *parentWidget)
{
    if (!fileItemInfos.isLocal()) {
        return {};
    }

    QStringList localPaths;
    const QList<QUrl> urls = fileItemInfos.urlList();
    for (const QUrl &url : urls) {
        if (url.isLocalFile()) {
            localPaths.append(QDir::cleanPath(url.toLocalFile()));
        }
    }
    if (localPaths.isEmpty() || !isCloudManagedPath(localPaths.first())) {
        return {};
    }

    auto *menu = new QMenu(QStringLiteral("Milu Deer 按需同步"), parentWidget);
    menu->setIcon(QIcon::fromTheme(QStringLiteral("milu-deer-sync-cloud"),
                                   QIcon::fromTheme(QStringLiteral("folder-cloud"))));

    auto addItem = [&](const QString &label, const QString &iconName, const QString &actionCode) {
        QAction *act = menu->addAction(QIcon::fromTheme(iconName), label);
        connect(act, &QAction::triggered, this, [this, actionCode, localPaths]() {
            dispatchCloudAction(actionCode, localPaths);
        });
    };

    addItem(QStringLiteral("下载到本地"), QStringLiteral("download"), QStringLiteral("HYDRATE"));
    addItem(QStringLiteral("释放本地空间"), QStringLiteral("edit-clear"), QStringLiteral("DEHYDRATE"));
    menu->addSeparator();
    addItem(QStringLiteral("始终存储本地"), QStringLiteral("pin"), QStringLiteral("PIN"));
    addItem(QStringLiteral("取消始终存储本地"), QStringLiteral("window-unpin"), QStringLiteral("UNPIN"));

    return {menu->menuAction()};
}

#include "miludeercloudactions.moc"
