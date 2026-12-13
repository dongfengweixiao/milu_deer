/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#include "nautilus-extension.h"

/* Minimal NautilusInfoProvider GInterface */
G_DEFINE_INTERFACE(NautilusInfoProvider, nautilus_info_provider, G_TYPE_OBJECT)

static void nautilus_info_provider_default_init(NautilusInfoProviderInterface *iface)
{
    (void)iface;
}

void nautilus_info_provider_update_complete_invoke(GClosure *update_complete,
                                                   NautilusInfoProvider *provider,
                                                   NautilusOperationHandle *handle,
                                                   NautilusOperationResult result)
{
    GValue args[3] = {G_VALUE_INIT, G_VALUE_INIT, G_VALUE_INIT};
    g_value_init(&args[0], G_TYPE_OBJECT);
    g_value_set_object(&args[0], provider);
    g_value_init(&args[1], G_TYPE_POINTER);
    g_value_set_pointer(&args[1], handle);
    g_value_init(&args[2], G_TYPE_INT);
    g_value_set_int(&args[2], (int)result);

    g_closure_invoke(update_complete, NULL, 3, args, NULL);

    g_value_unset(&args[0]);
    g_value_unset(&args[1]);
    g_value_unset(&args[2]);
}

/* Minimal NautilusFileInfo mock GObject */
struct _NautilusFileInfo {
    GObject parent_instance;
    GFile *location;
    GPtrArray *emblems;
    guint invalidations;
};

typedef struct {
    GObjectClass parent_class;
} NautilusFileInfoClass;

G_DEFINE_TYPE(NautilusFileInfo, nautilus_file_info, G_TYPE_OBJECT)

static void nautilus_file_info_finalize(GObject *obj)
{
    NautilusFileInfo *self = (NautilusFileInfo *)obj;
    g_clear_object(&self->location);
    g_clear_pointer(&self->emblems, g_ptr_array_unref);
    G_OBJECT_CLASS(nautilus_file_info_parent_class)->finalize(obj);
}

static void nautilus_file_info_class_init(NautilusFileInfoClass *klass)
{
    G_OBJECT_CLASS(klass)->finalize = nautilus_file_info_finalize;
}

static void nautilus_file_info_init(NautilusFileInfo *self)
{
    self->emblems = g_ptr_array_new_with_free_func(g_free);
}

NautilusFileInfo *mock_nautilus_file_info_new(const char *path)
{
    NautilusFileInfo *info = g_object_new(nautilus_file_info_get_type(), NULL);
    info->location = g_file_new_for_path(path);
    return info;
}

GFile *nautilus_file_info_get_location(NautilusFileInfo *file_info)
{
    return file_info->location != NULL ? g_object_ref(file_info->location) : NULL;
}

void nautilus_file_info_add_emblem(NautilusFileInfo *file_info, const char *emblem_name)
{
    g_ptr_array_add(file_info->emblems, g_strdup(emblem_name));
}

void nautilus_file_info_invalidate_extension_info(NautilusFileInfo *file_info)
{
    file_info->invalidations++;
}

const char *mock_nautilus_file_info_last_emblem(const NautilusFileInfo *file_info)
{
    if (file_info->emblems == NULL || file_info->emblems->len == 0) {
        return NULL;
    }
    return (const char *)g_ptr_array_index(file_info->emblems, file_info->emblems->len - 1);
}

guint mock_nautilus_file_info_emblem_count(const NautilusFileInfo *file_info)
{
    return file_info->emblems != NULL ? file_info->emblems->len : 0;
}

const char *mock_nautilus_file_info_emblem_at(const NautilusFileInfo *file_info, guint index)
{
    if (file_info->emblems == NULL || index >= file_info->emblems->len) {
        return NULL;
    }
    return (const char *)g_ptr_array_index(file_info->emblems, index);
}

guint mock_nautilus_file_info_invalidation_count(const NautilusFileInfo *file_info)
{
    return file_info->invalidations;
}

void mock_nautilus_file_info_reset_emblems(NautilusFileInfo *file_info)
{
    if (file_info->emblems != NULL) {
        g_ptr_array_set_size(file_info->emblems, 0);
    }
}

/* Minimal GTypeModule mock for registering dynamic GTypes */
typedef struct {
    GTypeModule parent_instance;
} MockTypeModule;

typedef struct {
    GTypeModuleClass parent_class;
} MockTypeModuleClass;

G_DEFINE_TYPE(MockTypeModule, mock_type_module, G_TYPE_TYPE_MODULE)

static gboolean mock_type_module_load(GTypeModule *module)
{
    (void)module;
    return TRUE;
}

static void mock_type_module_unload(GTypeModule *module)
{
    (void)module;
}

static void mock_type_module_class_init(MockTypeModuleClass *klass)
{
    GTypeModuleClass *module_class = G_TYPE_MODULE_CLASS(klass);
    module_class->load = mock_type_module_load;
    module_class->unload = mock_type_module_unload;
}

static void mock_type_module_init(MockTypeModule *self)
{
    (void)self;
}

GTypeModule *mock_nautilus_type_module_new(void)
{
    GTypeModule *module = g_object_new(mock_type_module_get_type(), NULL);
    g_type_module_set_name(module, "mock-milu-nautilus");
    g_type_module_use(module);
    return module;
}
