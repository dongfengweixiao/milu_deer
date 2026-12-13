/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#ifndef MILUDEEROVERLAYPLUGIN_H
#define MILUDEEROVERLAYPLUGIN_H

#include <KOverlayIconPlugin>

#include <QByteArray>
#include <QHash>
#include <QLocalSocket>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QUrl>

class MiluDeerOverlayPlugin : public KOverlayIconPlugin
{
    Q_OBJECT
    Q_PLUGIN_METADATA(IID "org.kde.overlayicon.miludeer" FILE "miludeeroverlayplugin.json")

public:
    explicit MiluDeerOverlayPlugin(QObject *parent = nullptr);
    ~MiluDeerOverlayPlugin() override;

    QStringList getOverlays(const QUrl &url) override;

private Q_SLOTS:
    void tryConnect();
    void onConnected();
    void onDisconnected();
    void onReadyRead();
    void onSocketError(QLocalSocket::LocalSocketError error);

private:
    static QString resolveSocketPath();
    static QString normalizePath(const QString &path);
    static bool isPathUnderRoot(const QString &path, const QString &root);
    static QString resolveIconToken(const QString &customName, const QString &fallbackName);
    static QStringList overlaysForStatusCode(const QString &code);

    bool isUnderRegisteredRoot(const QString &path) const;
    void trackUrlPath(const QString &path);
    void sendLine(const QString &line);
    void requestStatus(const QString &path);
    void processLine(const QString &line);
    void handleRegisterPath(const QString &rawRoot);
    void handleUnregisterPath(const QString &rawRoot);
    void handleUpdateView(const QString &rawDir);
    void handleStatusResponse(const QString &code, const QString &rawPath);
    void clearAllOverlays();

    QLocalSocket *m_socket = nullptr;
    QTimer *m_reconnectTimer = nullptr;
    QByteArray m_readBuffer;
    QSet<QString> m_registeredPaths;
    QHash<QString, QStringList> m_cache;
    QSet<QString> m_inFlight;
    QSet<QString> m_trackedPaths;
};

#endif // MILUDEEROVERLAYPLUGIN_H
