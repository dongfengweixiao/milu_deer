/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#include "milu_nautilus_extension.h"
#include "milu_status_client.h"

#include <gio/gio.h>

typedef struct {
    GObject parent_instance;
    MiluStatusClient *client;
    GHashTable *tracked_files; /* NautilusFileInfo* (weak) -> char* normalized path */
    GPtrArray *pending_updates; /* PendingUpdate* */
} MiluNautilusProvider;

typedef struct {
    GObjectClass parent_class;
} MiluNautilusProviderClass;

typedef struct {
    MiluNautilusProvider *provider;
    NautilusFileInfo *file;
    GClosure *update_complete;
    char *path;
} PendingUpdate;

static GType provider_types[1] = {0};

static void milu_nautilus_info_provider_iface_init(NautilusInfoProviderInterface *iface);

G_DEFINE_DYNAMIC_TYPE_EXTENDED(MiluNautilusProvider,
                               milu_nautilus_provider,
                               G_TYPE_OBJECT,
                               0,
                               G_IMPLEMENT_INTERFACE_DYNAMIC(NAUTILUS_TYPE_INFO_PROVIDER,
                                                             milu_nautilus_info_provider_iface_init))

static void pending_update_free(PendingUpdate *pending)
{
    if (pending == NULL) {
        return;
    }
    g_clear_object(&pending->file);
    if (pending->update_complete != NULL) {
        g_closure_unref(pending->update_complete);
        pending->update_complete = NULL;
    }
    g_free(pending->path);
    g_free(pending);
}

static void on_file_info_disposed(gpointer data, GObject *where_the_object_was)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)data;
    if (self->tracked_files != NULL) {
        g_hash_table_remove(self->tracked_files, where_the_object_was);
    }
}

static void track_file_info(MiluNautilusProvider *self, NautilusFileInfo *file, const char *norm_path)
{
    if (self->tracked_files == NULL || file == NULL || norm_path == NULL || *norm_path == '\0') {
        return;
    }

    if (!g_hash_table_contains(self->tracked_files, file)) {
        g_object_weak_ref(G_OBJECT(file), on_file_info_disposed, self);
    }
    g_hash_table_replace(self->tracked_files, file, g_strdup(norm_path));
}

static void invalidate_matching_files(MiluNautilusProvider *self,
                                      const char *target_path,
                                      gboolean match_subtree,
                                      gboolean include_ancestors,
                                      GHashTable *skip_files)
{
    if (self->tracked_files == NULL) {
        return;
    }

    GPtrArray *to_invalidate = g_ptr_array_new_with_free_func(g_object_unref);
    GHashTableIter iter;
    gpointer key = NULL;
    gpointer val = NULL;

    g_hash_table_iter_init(&iter, self->tracked_files);
    while (g_hash_table_iter_next(&iter, &key, &val)) {
        NautilusFileInfo *file = (NautilusFileInfo *)key;
        const char *file_path = (const char *)val;

        if (skip_files != NULL && g_hash_table_contains(skip_files, file)) {
            continue;
        }

        gboolean matches = FALSE;
        if (target_path == NULL) {
            matches = TRUE;
        } else if (!match_subtree) {
            matches = (g_strcmp0(file_path, target_path) == 0);
        } else {
            matches = milu_status_client_is_path_under_root(file_path, target_path)
                || (include_ancestors
                    && milu_status_client_is_path_under_root(target_path, file_path));
        }

        if (matches) {
            g_ptr_array_add(to_invalidate, g_object_ref(file));
        }
    }

    for (guint i = 0; i < to_invalidate->len; i++) {
        NautilusFileInfo *file = (NautilusFileInfo *)g_ptr_array_index(to_invalidate, i);
        nautilus_file_info_invalidate_extension_info(file);
    }

    g_ptr_array_unref(to_invalidate);
}

static void apply_emblems_csv(NautilusFileInfo *file, const char *emblems_csv)
{
    if (file == NULL || emblems_csv == NULL || *emblems_csv == '\0') {
        return;
    }
    char **parts = g_strsplit(emblems_csv, ",", -1);
    for (gsize i = 0; parts[i] != NULL; i++) {
        if (*parts[i] != '\0') {
            nautilus_file_info_add_emblem(file, parts[i]);
        }
    }
    g_strfreev(parts);
}

static void complete_pending_for_condition(MiluNautilusProvider *self,
                                           const char *match_path,
                                           gboolean match_subtree,
                                           const char *emblem,
                                           GHashTable *completed_files_out)
{
    if (self->pending_updates == NULL || self->pending_updates->len == 0) {
        return;
    }

    GPtrArray *ready = g_ptr_array_new();
    for (guint i = self->pending_updates->len; i > 0; i--) {
        PendingUpdate *pending = (PendingUpdate *)g_ptr_array_index(self->pending_updates, i - 1);
        gboolean matches = FALSE;
        if (match_path == NULL) {
            matches = TRUE;
        } else if (!match_subtree) {
            matches = (g_strcmp0(pending->path, match_path) == 0);
        } else {
            matches = milu_status_client_is_path_under_root(pending->path, match_path);
        }

        if (matches) {
            g_ptr_array_remove_index_fast(self->pending_updates, i - 1);
            g_ptr_array_add(ready, pending);
        }
    }

    for (guint i = 0; i < ready->len; i++) {
        PendingUpdate *pending = (PendingUpdate *)g_ptr_array_index(ready, i);
        apply_emblems_csv(pending->file, emblem);
        if (completed_files_out != NULL) {
            g_hash_table_add(completed_files_out, pending->file);
        }
        nautilus_info_provider_update_complete_invoke(pending->update_complete,
                                                      NAUTILUS_INFO_PROVIDER(self),
                                                      (NautilusOperationHandle *)pending,
                                                      NAUTILUS_OPERATION_COMPLETE);
        pending_update_free(pending);
    }

    g_ptr_array_unref(ready);
}

static void on_status_changed(const char *path, const char *emblem_name, gpointer user_data)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)user_data;
    GHashTable *just_completed = g_hash_table_new(g_direct_hash, g_direct_equal);

    complete_pending_for_condition(self, path, FALSE, emblem_name, just_completed);
    invalidate_matching_files(self, path, FALSE, FALSE, just_completed);

    g_hash_table_unref(just_completed);
}

static void on_view_invalidated(const char *dir_path, gpointer user_data)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)user_data;
    invalidate_matching_files(self, dir_path, TRUE, TRUE, NULL);
}

static void on_root_registered(const char *root_path, gpointer user_data)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)user_data;
    invalidate_matching_files(self, root_path, TRUE, FALSE, NULL);
}

static void on_root_unregistered(const char *root_path, gpointer user_data)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)user_data;
    complete_pending_for_condition(self, root_path, TRUE, NULL, NULL);
    invalidate_matching_files(self, root_path, TRUE, FALSE, NULL);
}

static void on_disconnected(gpointer user_data)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)user_data;
    complete_pending_for_condition(self, NULL, TRUE, NULL, NULL);
    invalidate_matching_files(self, NULL, TRUE, FALSE, NULL);
}

static NautilusOperationResult milu_update_file_info(NautilusInfoProvider *provider,
                                                     NautilusFileInfo *file,
                                                     GClosure *update_complete,
                                                     NautilusOperationHandle **handle)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)provider;

    GFile *location = nautilus_file_info_get_location(file);
    if (location == NULL) {
        return NAUTILUS_OPERATION_COMPLETE;
    }

    char *raw_path = g_file_get_path(location);
    g_object_unref(location);
    if (raw_path == NULL) {
        /* Non-local URI (e.g. sftp://, trash://) */
        return NAUTILUS_OPERATION_COMPLETE;
    }

    char *norm_path = milu_status_client_normalize_path(raw_path);
    g_free(raw_path);
    if (*norm_path == '\0') {
        g_free(norm_path);
        return NAUTILUS_OPERATION_COMPLETE;
    }

    track_file_info(self, file, norm_path);

    if (!milu_status_client_is_connected(self->client)
        || !milu_status_client_is_under_registered_root(self->client, norm_path)) {
        g_free(norm_path);
        return NAUTILUS_OPERATION_COMPLETE;
    }

    const char *cached_emblem = NULL;
    if (milu_status_client_lookup_cached(self->client, norm_path, &cached_emblem)) {
        apply_emblems_csv(file, cached_emblem);
        g_free(norm_path);
        return NAUTILUS_OPERATION_COMPLETE;
    }

    PendingUpdate *pending = g_new0(PendingUpdate, 1);
    pending->provider = self;
    pending->file = g_object_ref(file);
    pending->update_complete = g_closure_ref(update_complete);
    pending->path = norm_path;

    g_ptr_array_add(self->pending_updates, pending);
    if (handle != NULL) {
        *handle = (NautilusOperationHandle *)pending;
    }

    milu_status_client_request_status(self->client, pending->path);
    return NAUTILUS_OPERATION_IN_PROGRESS;
}

static void milu_cancel_update(NautilusInfoProvider *provider, NautilusOperationHandle *handle)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)provider;
    if (self->pending_updates == NULL || handle == NULL) {
        return;
    }

    for (guint i = 0; i < self->pending_updates->len; i++) {
        PendingUpdate *pending = (PendingUpdate *)g_ptr_array_index(self->pending_updates, i);
        if ((NautilusOperationHandle *)pending == handle) {
            g_ptr_array_remove_index_fast(self->pending_updates, i);
            pending_update_free(pending);
            return;
        }
    }
}

static void milu_nautilus_info_provider_iface_init(NautilusInfoProviderInterface *iface)
{
    iface->update_file_info = milu_update_file_info;
    iface->cancel_update = milu_cancel_update;
}

static void milu_nautilus_provider_init(MiluNautilusProvider *self)
{
    self->tracked_files = g_hash_table_new_full(g_direct_hash, g_direct_equal, NULL, g_free);
    self->pending_updates = g_ptr_array_new();

    MiluStatusClientCallbacks callbacks = {
        .on_status_changed = on_status_changed,
        .on_view_invalidated = on_view_invalidated,
        .on_root_registered = on_root_registered,
        .on_root_unregistered = on_root_unregistered,
        .on_disconnected = on_disconnected,
    };
    self->client = milu_status_client_new(&callbacks, self);
}

static void milu_nautilus_provider_dispose(GObject *object)
{
    MiluNautilusProvider *self = (MiluNautilusProvider *)object;

    if (self->client != NULL) {
        milu_status_client_free(self->client);
        self->client = NULL;
    }

    if (self->pending_updates != NULL) {
        for (guint i = 0; i < self->pending_updates->len; i++) {
            pending_update_free((PendingUpdate *)g_ptr_array_index(self->pending_updates, i));
        }
        g_ptr_array_unref(self->pending_updates);
        self->pending_updates = NULL;
    }

    if (self->tracked_files != NULL) {
        GHashTableIter iter;
        gpointer key = NULL;
        g_hash_table_iter_init(&iter, self->tracked_files);
        while (g_hash_table_iter_next(&iter, &key, NULL)) {
            g_object_weak_unref(G_OBJECT(key), on_file_info_disposed, self);
        }
        g_hash_table_unref(self->tracked_files);
        self->tracked_files = NULL;
    }

    G_OBJECT_CLASS(milu_nautilus_provider_parent_class)->dispose(object);
}

static void milu_nautilus_provider_class_init(MiluNautilusProviderClass *klass)
{
    GObjectClass *object_class = G_OBJECT_CLASS(klass);
    object_class->dispose = milu_nautilus_provider_dispose;
}

static void milu_nautilus_provider_class_finalize(MiluNautilusProviderClass *klass)
{
    (void)klass;
}

G_MODULE_EXPORT void nautilus_module_initialize(GTypeModule *module)
{
    milu_nautilus_provider_register_type(module);
    provider_types[0] = MILU_TYPE_NAUTILUS_PROVIDER;
}

G_MODULE_EXPORT void nautilus_module_shutdown(void)
{
}

G_MODULE_EXPORT void nautilus_module_list_types(const GType **types, int *num_types)
{
    *types = provider_types;
    *num_types = G_N_ELEMENTS(provider_types);
}
