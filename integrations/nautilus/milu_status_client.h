/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#ifndef MILU_STATUS_CLIENT_H
#define MILU_STATUS_CLIENT_H

#include <glib.h>

G_BEGIN_DECLS

typedef struct _MiluStatusClient MiluStatusClient;

typedef struct {
    void (*on_status_changed)(const char *path, const char *emblem_name, gpointer user_data);
    void (*on_view_invalidated)(const char *dir_path, gpointer user_data);
    void (*on_root_registered)(const char *root_path, gpointer user_data);
    void (*on_root_unregistered)(const char *root_path, gpointer user_data);
    void (*on_disconnected)(gpointer user_data);
} MiluStatusClientCallbacks;

MiluStatusClient *milu_status_client_new(const MiluStatusClientCallbacks *callbacks,
                                         gpointer user_data);
void milu_status_client_free(MiluStatusClient *client);

char *milu_status_client_resolve_socket_path(void);
char *milu_status_client_normalize_path(const char *path);
gboolean milu_status_client_is_path_under_root(const char *path, const char *root);
const char *milu_status_client_emblem_for_code(const char *code);

gboolean milu_status_client_is_connected(const MiluStatusClient *client);
gboolean milu_status_client_is_under_registered_root(const MiluStatusClient *client,
                                                     const char *path);
gboolean milu_status_client_lookup_cached(const MiluStatusClient *client,
                                          const char *path,
                                          const char **out_emblem);
void milu_status_client_request_status(MiluStatusClient *client, const char *path);
void milu_status_client_send_action(MiluStatusClient *client,
                                    const char *action_name,
                                    const char *path);

G_END_DECLS

#endif /* MILU_STATUS_CLIENT_H */
