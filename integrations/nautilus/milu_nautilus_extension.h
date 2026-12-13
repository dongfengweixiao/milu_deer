/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#ifndef MILU_NAUTILUS_EXTENSION_H
#define MILU_NAUTILUS_EXTENSION_H

#include <glib-object.h>
#include <nautilus-extension.h>

G_BEGIN_DECLS

#define MILU_TYPE_NAUTILUS_PROVIDER (milu_nautilus_provider_get_type())

GType milu_nautilus_provider_get_type(void);

G_MODULE_EXPORT void nautilus_module_initialize(GTypeModule *module);
G_MODULE_EXPORT void nautilus_module_shutdown(void);
G_MODULE_EXPORT void nautilus_module_list_types(const GType **types, int *num_types);

G_END_DECLS

#endif /* MILU_NAUTILUS_EXTENSION_H */
