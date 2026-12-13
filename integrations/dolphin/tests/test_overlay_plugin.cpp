/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#include <KOverlayIconPlugin>

#include <QCoreApplication>
#include <QDir>
#include <QLocalServer>
#include <QLocalSocket>
#include <QPluginLoader>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>

class OverlayPluginTest : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void loadsPluginAndHandlesTwoWaySyncStatusLifecycle();
};

void OverlayPluginTest::loadsPluginAndHandlesTwoWaySyncStatusLifecycle()
{
    QTemporaryDir tempDir;
    QVERIFY(tempDir.isValid());

    const QString socketPath = tempDir.filePath(QStringLiteral("dolphin-status.sock"));
    qputenv("MILU_DEER_STATUS_SOCKET", socketPath.toUtf8());

    QLocalServer server;
    QLocalServer::removeServer(socketPath);
    QVERIFY(server.listen(socketPath));

    QLocalSocket *serverPeer = nullptr;
    QStringList receivedCommands;
    const QString rootPath = tempDir.filePath(QStringLiteral("TwoWayCloudRoot"));
    const QString mirrorRootPath = tempDir.filePath(QStringLiteral("DownloadMirrorRoot"));
    const QString filePath = rootPath + QStringLiteral("/doc.txt");

    QObject::connect(&server, &QLocalServer::newConnection, &server, [&]() {
        serverPeer = server.nextPendingConnection();
        QObject::connect(serverPeer, &QLocalSocket::readyRead, serverPeer, [&, serverPeer]() {
            while (serverPeer->canReadLine()) {
                const QString line = QString::fromUtf8(serverPeer->readLine()).trimmed();
                receivedCommands.append(line);
                if (line == QLatin1String("GET_REGISTERED_PATHS")) {
                    serverPeer->write(QStringLiteral("REGISTER_PATH:%1\n").arg(rootPath).toUtf8());
                    serverPeer->write(QStringLiteral("REGISTER_PATH:%1\n").arg(mirrorRootPath).toUtf8());
                    serverPeer->flush();
                } else if (line == QStringLiteral("RETRIEVE_FILE_STATUS:%1").arg(rootPath)) {
                    serverPeer->write(QStringLiteral("STATUS:ROOT_TWO_WAY_CLOUD:%1\n").arg(rootPath).toUtf8());
                    serverPeer->flush();
                } else if (line == QStringLiteral("RETRIEVE_FILE_STATUS:%1").arg(mirrorRootPath)) {
                    serverPeer->write(QStringLiteral("STATUS:ROOT_DOWNLOAD_MIRROR:%1\n").arg(mirrorRootPath).toUtf8());
                    serverPeer->flush();
                } else if (line == QStringLiteral("RETRIEVE_FILE_STATUS:%1").arg(filePath)) {
                    serverPeer->write(QStringLiteral("STATUS:SYNC:%1\n").arg(filePath).toUtf8());
                    serverPeer->flush();
                }
            }
        });
    });

    const QString pluginPath = QString::fromUtf8(MILU_DEER_PLUGIN_PATH);
    QPluginLoader loader(pluginPath);
    QObject *rawInstance = loader.instance();
    QVERIFY2(rawInstance != nullptr, qPrintable(loader.errorString()));

    auto *plugin = qobject_cast<KOverlayIconPlugin *>(rawInstance);
    QVERIFY(plugin != nullptr);

    QSignalSpy overlaySpy(plugin, &KOverlayIconPlugin::overlaysChanged);
    QVERIFY(overlaySpy.isValid());

    // Wait for plugin to connect, receive REGISTER_PATHs, and fetch root statuses
    QTRY_VERIFY_WITH_TIMEOUT(serverPeer != nullptr, 3000);
    QTRY_VERIFY_WITH_TIMEOUT(!plugin->getOverlays(QUrl::fromLocalFile(rootPath)).isEmpty(), 3000);
    QTRY_VERIFY_WITH_TIMEOUT(!plugin->getOverlays(QUrl::fromLocalFile(mirrorRootPath)).isEmpty(), 3000);

    const QStringList rootOverlays = plugin->getOverlays(QUrl::fromLocalFile(rootPath));
    QCOMPARE(rootOverlays.size(), 1);
    QVERIFY(!rootOverlays.first().isEmpty());

    const QStringList mirrorRootOverlays = plugin->getOverlays(QUrl::fromLocalFile(mirrorRootPath));
    QCOMPARE(mirrorRootOverlays.size(), 1);
    QVERIFY(!mirrorRootOverlays.first().isEmpty());

    // Push comma-separated multi-overlay on root (mode badge + live syncing state)
    overlaySpy.clear();
    serverPeer->write(QStringLiteral("STATUS:ROOT_TWO_WAY_CLOUD,SYNC:%1\n").arg(rootPath).toUtf8());
    serverPeer->flush();
    QTRY_COMPARE_WITH_TIMEOUT(overlaySpy.count(), 1, 3000);
    const QStringList dualRootOverlays = plugin->getOverlays(QUrl::fromLocalFile(rootPath));
    QCOMPARE(dualRootOverlays.size(), 2);
    QCOMPARE(dualRootOverlays.at(0), rootOverlays.first());
    QVERIFY(dualRootOverlays.at(1) != dualRootOverlays.at(0));

    // Query a file inside the sync root: first call is async (non-blocking)
    overlaySpy.clear();
    QVERIFY(plugin->getOverlays(QUrl::fromLocalFile(filePath)).isEmpty());
    QTRY_VERIFY_WITH_TIMEOUT(!overlaySpy.isEmpty(), 3000);

    const QStringList syncingOverlays = plugin->getOverlays(QUrl::fromLocalFile(filePath));
    QCOMPARE(syncingOverlays.size(), 1);
    QCOMPARE(syncingOverlays.first(), dualRootOverlays.at(1));

    // Push live status update to ERROR
    overlaySpy.clear();
    serverPeer->write(QStringLiteral("STATUS:ERROR:%1\n").arg(filePath).toUtf8());
    serverPeer->flush();
    QTRY_COMPARE_WITH_TIMEOUT(overlaySpy.count(), 1, 3000);
    const QStringList errorOverlays = plugin->getOverlays(QUrl::fromLocalFile(filePath));
    QCOMPARE(errorOverlays.size(), 1);
    QVERIFY(errorOverlays.first() != syncingOverlays.first());

    // Unregister root should clear overlays immediately
    overlaySpy.clear();
    serverPeer->write(QStringLiteral("UNREGISTER_PATH:%1\n").arg(rootPath).toUtf8());
    serverPeer->flush();
    QTRY_VERIFY_WITH_TIMEOUT(!overlaySpy.isEmpty(), 3000);
    QVERIFY(plugin->getOverlays(QUrl::fromLocalFile(filePath)).isEmpty());
    QVERIFY(plugin->getOverlays(QUrl::fromLocalFile(rootPath)).isEmpty());

    // Unrelated path returns empty without sending unnecessary requests
    const QString outsidePath = tempDir.filePath(QStringLiteral("OtherFolder/a.txt"));
    QVERIFY(plugin->getOverlays(QUrl::fromLocalFile(outsidePath)).isEmpty());
}

QTEST_MAIN(OverlayPluginTest)
#include "test_overlay_plugin.moc"
