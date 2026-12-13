/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#ifndef MILUDEERCLOUDACTIONS_H
#define MILUDEERCLOUDACTIONS_H

#include <KAbstractFileItemActionPlugin>
#include <KFileItemListProperties>

#include <QAction>
#include <QList>
#include <QString>
#include <QStringList>

class MiluDeerCloudActionsPlugin : public KAbstractFileItemActionPlugin
{
    Q_OBJECT

public:
    explicit MiluDeerCloudActionsPlugin(QObject *parent, const QVariantList &args);
    ~MiluDeerCloudActionsPlugin() override = default;

    QList<QAction *> actions(const KFileItemListProperties &fileItemInfos,
                             QWidget *parentWidget) override;

private:
    static QString resolveSocketPath();
    static bool isCloudManagedPath(const QString &absPath);
    void dispatchCloudAction(const QString &actionCode, const QStringList &paths);
};

#endif // MILUDEERCLOUDACTIONS_H
