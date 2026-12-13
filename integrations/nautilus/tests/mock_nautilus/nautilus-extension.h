/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 *
 * Test-only shim matching the official GNOME libnautilus-extension-4 C ABI,
 * allowing unit/integration testing of milu_nautilus_extension.c on systems
 * where libnautilus-extension-4 is not installed (e.g. KDE desktops / CI).
 */

#ifndef NAUTILUS_EXTENSION_H
#define NAUTILUS_EXTENSION_H

#include <gio/gio.h>
#include <glib-object.h>

G_BEGIN_DECLS

typedef enum {
    NAUTILUS_OPERATION_COMPLETE,
    NAUTILUS_OPERATION_FAILED,
    NAUTILUS_OPERATION_IN_PROGRESS
} NautilusOperationResult;

typedef struct _NautilusOperationHandle NautilusOperationHandle;
typedef struct _NautilusFileInfo NautilusFileInfo;
typedef struct _NautilusInfoProvider NautilusInfoProvider;

#define NAUTILUS_TYPE_INFO_PROVIDER (nautilus_info_provider_get_type())
#define NAUTILUS_INFO_PROVIDER(obj) \
    (G_TYPE_CHECK_INSTANCE_CAST((obj), NAUTILUS_TYPE_INFO_PROVIDER, NautilusInfoProvider))

typedef struct _NautilusInfoProviderInterface {
    GTypeInterface g_iface;

    NautilusOperationResult (*update_file_info)(NautilusInfoProvider *provider,
                                                NautilusFileInfo *file,
                                                GClosure *update_complete,
                                                NautilusOperationHandle **handle);
    void (*cancel_update)(NautilusInfoProvider *provider, NautilusOperationHandle *handle);
} NautilusInfoProviderInterface;

GType nautilus_info_provider_get_type(void);

void nautilus_info_provider_update_complete_invoke(GClosure *update_complete,
                                                   NautilusInfoProvider *provider,
                                                   NautilusOperationHandle *handle,
                                                   NautilusOperationResult result);

GFile *nautilus_file_info_get_location(NautilusFileInfo *file_info);
void nautilus_file_info_add_emblem(NautilusFileInfo *file_info, const char *emblem_name);
void nautilus_file_info_invalidate_extension_info(NautilusFileInfo *file_info);

/* Test helpers implemented in mock_nautilus.c */
NautilusFileInfo *mock_nautilus_file_info_new(const char *path);
const char *mock_nautilus_file_info_last_emblem(const NautilusFileInfo *file_info);
guint mock_nautilus_file_info_emblem_count(const NautilusFileInfo *file_info);
const char *mock_nautilus_file_info_emblem_at(const NautilusFileInfo *file_info, guint index);
guint mock_nautilus_file_info_invalidation_count(const NautilusFileInfo *file_info);
void mock_nautilus_file_info_reset_emblems(NautilusFileInfo *file_info);
GTypeModule *mock_nautilus_type_module_new(void);

G_END_DECLS

#endif /* NAUTILUS_EXTENSION_H */
