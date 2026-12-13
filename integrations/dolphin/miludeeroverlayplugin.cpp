/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#include "miludeeroverlayplugin.h"

#include <QDir>
#include <QFileInfo>
#include <QIcon>
#include <QStandardPaths>

#include <unistd.h>

namespace
{
constexpr int kReconnectIntervalMs = 3000;
constexpr int kMaxTrackedPaths = 20000;
}

MiluDeerOverlayPlugin::MiluDeerOverlayPlugin(QObject *parent)
    : KOverlayIconPlugin(parent)
    , m_socket(new QLocalSocket(this))
    , m_reconnectTimer(new QTimer(this))
{
    m_reconnectTimer->setInterval(kReconnectIntervalMs);
    m_reconnectTimer->setSingleShot(false);

    connect(m_socket, &QLocalSocket::connected, this, &MiluDeerOverlayPlugin::onConnected);
    connect(m_socket, &QLocalSocket::disconnected, this, &MiluDeerOverlayPlugin::onDisconnected);
    connect(m_socket, &QLocalSocket::readyRead, this, &MiluDeerOverlayPlugin::onReadyRead);
    connect(m_socket, &QLocalSocket::errorOccurred, this, &MiluDeerOverlayPlugin::onSocketError);
    connect(m_reconnectTimer, &QTimer::timeout, this, &MiluDeerOverlayPlugin::tryConnect);

    tryConnect();
}

MiluDeerOverlayPlugin::~MiluDeerOverlayPlugin()
{
    m_reconnectTimer->stop();
    if (m_socket && m_socket->state() != QLocalSocket::UnconnectedState) {
        m_socket->abort();
    }
}

QString MiluDeerOverlayPlugin::resolveSocketPath()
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

QString MiluDeerOverlayPlugin::normalizePath(const QString &path)
{
    QString clean = QDir::cleanPath(path.trimmed());
    while (clean.size() > 1 && clean.endsWith(QLatin1Char('/'))) {
        clean.chop(1);
    }
    return clean;
}

bool MiluDeerOverlayPlugin::isPathUnderRoot(const QString &path, const QString &root)
{
    if (path == root) {
        return true;
    }
    if (root == QLatin1String("/")) {
        return path.startsWith(QLatin1Char('/'));
    }
    return path.size() > root.size()
        && path.startsWith(root)
        && path.at(root.size()) == QLatin1Char('/');
}

QString MiluDeerOverlayPlugin::resolveIconToken(const QString &customName, const QString &fallbackName)
{
    if (QIcon::hasThemeIcon(customName)) {
        return customName;
    }

    const QString relIcon = QStringLiteral("icons/hicolor/scalable/emblems/%1.svg").arg(customName);
    const QString installedPath = QStandardPaths::locate(QStandardPaths::GenericDataLocation, relIcon);
    if (!installedPath.isEmpty() && QFileInfo::exists(installedPath)) {
        return installedPath;
    }

    return fallbackName;
}

static QString singleIconForCode(const QString &upper,
                                 QString (*resolveFn)(const QString &, const QString &))
{
    if (upper == QLatin1String("ROOT_TWO_WAY")) {
        return resolveFn(QStringLiteral("milu-deer-root-two-way"), QStringLiteral("folder-sync"));
    }
    if (upper == QLatin1String("ROOT_TWO_WAY_CLOUD")) {
        return resolveFn(QStringLiteral("milu-deer-root-two-way-cloud"), QStringLiteral("folder-cloud"));
    }
    if (upper == QLatin1String("ROOT_DOWNLOAD_ONLY")) {
        return resolveFn(QStringLiteral("milu-deer-root-download-only"), QStringLiteral("download"));
    }
    if (upper == QLatin1String("ROOT_DOWNLOAD_MIRROR")) {
        return resolveFn(QStringLiteral("milu-deer-root-download-mirror"), QStringLiteral("folder-download"));
    }
    if (upper == QLatin1String("ROOT_UPLOAD_ONLY")) {
        return resolveFn(QStringLiteral("milu-deer-root-upload-only"), QStringLiteral("vcs-push"));
    }
    if (upper == QLatin1String("ROOT_UPLOAD_MIRROR")) {
        return resolveFn(QStringLiteral("milu-deer-root-upload-mirror"), QStringLiteral("go-up"));
    }
    if (upper == QLatin1String("OK")) {
        return resolveFn(QStringLiteral("milu-deer-sync-ok"), QStringLiteral("emblem-checked"));
    }
    if (upper == QLatin1String("CLOUD")) {
        return resolveFn(QStringLiteral("milu-deer-sync-cloud"), QStringLiteral("folder-cloud"));
    }
    if (upper == QLatin1String("PINNED")) {
        return resolveFn(QStringLiteral("milu-deer-sync-pinned"), QStringLiteral("emblem-checked"));
    }
    if (upper == QLatin1String("SYNC")) {
        return resolveFn(QStringLiteral("milu-deer-sync-syncing"), QStringLiteral("emblem-synchronizing-symbolic"));
    }
    if (upper == QLatin1String("PENDING")) {
        return resolveFn(QStringLiteral("milu-deer-sync-pending"), QStringLiteral("vcs-locally-modified"));
    }
    if (upper == QLatin1String("ERROR")) {
        return resolveFn(QStringLiteral("milu-deer-sync-error"), QStringLiteral("emblem-error"));
    }
    if (upper == QLatin1String("CONFLICT")) {
        return resolveFn(QStringLiteral("milu-deer-sync-conflict"), QStringLiteral("emblem-warning"));
    }
    if (upper == QLatin1String("PAUSED")) {
        return resolveFn(QStringLiteral("milu-deer-sync-paused"), QStringLiteral("emblem-pause"));
    }
    if (upper == QLatin1String("IGNORE")) {
        return resolveFn(QStringLiteral("milu-deer-sync-ignored"), QStringLiteral("emblem-unavailable"));
    }
    return {};
}

QStringList MiluDeerOverlayPlugin::overlaysForStatusCode(const QString &code)
{
    QStringList overlays;
    const QStringList parts = code.split(QLatin1Char(','), Qt::SkipEmptyParts);
    for (const QString &part : parts) {
        const QString icon = singleIconForCode(part.trimmed().toUpper(), &MiluDeerOverlayPlugin::resolveIconToken);
        if (!icon.isEmpty() && !overlays.contains(icon)) {
            overlays.append(icon);
        }
    }
    return overlays;
}

bool MiluDeerOverlayPlugin::isUnderRegisteredRoot(const QString &path) const
{
    for (const QString &root : m_registeredPaths) {
        if (isPathUnderRoot(path, root)) {
            return true;
        }
    }
    return false;
}

void MiluDeerOverlayPlugin::trackUrlPath(const QString &path)
{
    if (m_trackedPaths.size() >= kMaxTrackedPaths && !m_trackedPaths.contains(path)) {
        m_trackedPaths.clear();
    }
    m_trackedPaths.insert(path);
}

QStringList MiluDeerOverlayPlugin::getOverlays(const QUrl &url)
{
    if (!url.isLocalFile()) {
        return {};
    }

    const QString path = normalizePath(url.toLocalFile());
    if (path.isEmpty()) {
        return {};
    }

    trackUrlPath(path);

    if (m_socket->state() != QLocalSocket::ConnectedState) {
        if (!m_reconnectTimer->isActive()) {
            m_reconnectTimer->start();
        }
        return {};
    }

    if (!isUnderRegisteredRoot(path)) {
        return {};
    }

    const auto cached = m_cache.constFind(path);
    if (cached != m_cache.constEnd()) {
        return cached.value();
    }

    requestStatus(path);
    return {};
}

void MiluDeerOverlayPlugin::tryConnect()
{
    if (m_socket->state() == QLocalSocket::ConnectedState
        || m_socket->state() == QLocalSocket::ConnectingState) {
        return;
    }

    const QString socketPath = resolveSocketPath();
    if (!QFileInfo::exists(socketPath)) {
        if (!m_reconnectTimer->isActive()) {
            m_reconnectTimer->start();
        }
        return;
    }

    m_socket->connectToServer(socketPath);
}

void MiluDeerOverlayPlugin::onConnected()
{
    m_reconnectTimer->stop();
    m_readBuffer.clear();
    m_inFlight.clear();
    sendLine(QStringLiteral("VERSION"));
    sendLine(QStringLiteral("GET_REGISTERED_PATHS"));
}

void MiluDeerOverlayPlugin::onDisconnected()
{
    m_readBuffer.clear();
    clearAllOverlays();
    if (!m_reconnectTimer->isActive()) {
        m_reconnectTimer->start();
    }
}

void MiluDeerOverlayPlugin::onSocketError(QLocalSocket::LocalSocketError)
{
    if (m_socket->state() == QLocalSocket::UnconnectedState) {
        if (!m_reconnectTimer->isActive()) {
            m_reconnectTimer->start();
        }
    }
}

void MiluDeerOverlayPlugin::onReadyRead()
{
    m_readBuffer.append(m_socket->readAll());

    while (true) {
        const int newlineIdx = m_readBuffer.indexOf('\n');
        if (newlineIdx < 0) {
            break;
        }
        QByteArray rawLine = m_readBuffer.left(newlineIdx);
        m_readBuffer.remove(0, newlineIdx + 1);
        if (rawLine.endsWith('\r')) {
            rawLine.chop(1);
        }
        const QString line = QString::fromUtf8(rawLine);
        if (!line.isEmpty()) {
            processLine(line);
        }
    }
}

void MiluDeerOverlayPlugin::sendLine(const QString &line)
{
    if (m_socket->state() != QLocalSocket::ConnectedState) {
        return;
    }
    QByteArray payload = line.toUtf8();
    payload.append('\n');
    m_socket->write(payload);
}

void MiluDeerOverlayPlugin::requestStatus(const QString &path)
{
    if (m_inFlight.contains(path)) {
        return;
    }
    m_inFlight.insert(path);
    sendLine(QStringLiteral("RETRIEVE_FILE_STATUS:%1").arg(path));
}

void MiluDeerOverlayPlugin::processLine(const QString &line)
{
    if (line.startsWith(QLatin1String("VERSION:"))) {
        return;
    }

    if (line.startsWith(QLatin1String("REGISTER_PATH:"))) {
        handleRegisterPath(line.mid(14));
        return;
    }

    if (line.startsWith(QLatin1String("UNREGISTER_PATH:"))) {
        handleUnregisterPath(line.mid(16));
        return;
    }

    if (line.startsWith(QLatin1String("UPDATE_VIEW:"))) {
        handleUpdateView(line.mid(12));
        return;
    }

    if (line.startsWith(QLatin1String("STATUS:"))) {
        const int secondColon = line.indexOf(QLatin1Char(':'), 7);
        if (secondColon > 7) {
            const QString code = line.mid(7, secondColon - 7);
            const QString path = line.mid(secondColon + 1);
            handleStatusResponse(code, path);
        }
    }
}

void MiluDeerOverlayPlugin::handleRegisterPath(const QString &rawRoot)
{
    const QString root = normalizePath(rawRoot);
    if (root.isEmpty()) {
        return;
    }
    m_registeredPaths.insert(root);
    requestStatus(root);

    for (const QString &tracked : std::as_const(m_trackedPaths)) {
        if (isPathUnderRoot(tracked, root)) {
            m_cache.remove(tracked);
            m_inFlight.remove(tracked);
            requestStatus(tracked);
        }
    }
}

void MiluDeerOverlayPlugin::handleUnregisterPath(const QString &rawRoot)
{
    const QString root = normalizePath(rawRoot);
    if (root.isEmpty()) {
        return;
    }
    m_registeredPaths.remove(root);

    QStringList affected;
    for (auto it = m_cache.begin(); it != m_cache.end();) {
        if (isPathUnderRoot(it.key(), root)) {
            affected.append(it.key());
            it = m_cache.erase(it);
        } else {
            ++it;
        }
    }
    for (auto it = m_inFlight.begin(); it != m_inFlight.end();) {
        if (isPathUnderRoot(*it, root)) {
            it = m_inFlight.erase(it);
        } else {
            ++it;
        }
    }
    if (!affected.contains(root)) {
        affected.append(root);
    }

    for (const QString &path : affected) {
        Q_EMIT overlaysChanged(QUrl::fromLocalFile(path), {});
    }
}

void MiluDeerOverlayPlugin::handleUpdateView(const QString &rawDir)
{
    const QString dir = normalizePath(rawDir);
    if (dir.isEmpty()) {
        return;
    }

    QSet<QString> toRefresh;
    if (isUnderRegisteredRoot(dir)) {
        toRefresh.insert(dir);
    }

    // Collect cached and tracked items inside dir, plus ancestor dirs up to registered roots
    for (auto it = m_cache.begin(); it != m_cache.end();) {
        if (isPathUnderRoot(it.key(), dir) || isPathUnderRoot(dir, it.key())) {
            toRefresh.insert(it.key());
            it = m_cache.erase(it);
        } else {
            ++it;
        }
    }

    for (const QString &tracked : std::as_const(m_trackedPaths)) {
        if (isPathUnderRoot(tracked, dir) || isPathUnderRoot(dir, tracked)) {
            toRefresh.insert(tracked);
        }
    }

    for (const QString &path : std::as_const(toRefresh)) {
        m_inFlight.remove(path);
        if (isUnderRegisteredRoot(path) && m_socket->state() == QLocalSocket::ConnectedState) {
            requestStatus(path);
        } else {
            Q_EMIT overlaysChanged(QUrl::fromLocalFile(path), {});
        }
    }
}

void MiluDeerOverlayPlugin::handleStatusResponse(const QString &code, const QString &rawPath)
{
    const QString path = normalizePath(rawPath);
    if (path.isEmpty()) {
        return;
    }

    m_inFlight.remove(path);
    const QStringList overlays = overlaysForStatusCode(code);

    const auto existing = m_cache.constFind(path);
    if (existing != m_cache.constEnd() && existing.value() == overlays) {
        return;
    }

    m_cache.insert(path, overlays);
    Q_EMIT overlaysChanged(QUrl::fromLocalFile(path), overlays);
}

void MiluDeerOverlayPlugin::clearAllOverlays()
{
    const QStringList cachedPaths = m_cache.keys();
    m_registeredPaths.clear();
    m_inFlight.clear();
    m_cache.clear();

    for (const QString &path : cachedPaths) {
        Q_EMIT overlaysChanged(QUrl::fromLocalFile(path), {});
    }
}
