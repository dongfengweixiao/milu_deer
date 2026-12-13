/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#include "milu_status_client.h"

#include <gio/gio.h>
#include <gio/gunixsocketaddress.h>

#include <string.h>
#include <unistd.h>

#define MILU_RECONNECT_INTERVAL_SECS 3

struct _MiluStatusClient {
    MiluStatusClientCallbacks callbacks;
    gpointer user_data;

    GSocketClient *socket_client;
    GSocketConnection *connection;
    GDataInputStream *input;
    GOutputStream *output;
    GCancellable *cancellable;

    GQueue *write_queue;
    gboolean write_in_progress;
    gboolean connecting;
    guint reconnect_source_id;

    GHashTable *registered_roots; /* char* -> char* (set) */
    GHashTable *cache;            /* char* -> char* (emblem name or "" for NOP) */
    GHashTable *in_flight;        /* char* -> char* (set) */
};

static void try_connect(MiluStatusClient *client);
static void start_read_loop(MiluStatusClient *client);
static void flush_write_queue(MiluStatusClient *client);

char *milu_status_client_resolve_socket_path(void)
{
    const char *override_path = g_getenv("MILU_DEER_STATUS_SOCKET");
    if (override_path != NULL && *override_path != '\0') {
        char *trimmed = g_strstrip(g_strdup(override_path));
        if (*trimmed != '\0') {
            return trimmed;
        }
        g_free(trimmed);
    }

    const char *runtime_dir = g_getenv("XDG_RUNTIME_DIR");
    if (runtime_dir != NULL && *runtime_dir != '\0') {
        char *trimmed = g_strstrip(g_strdup(runtime_dir));
        if (*trimmed != '\0') {
            char *path = g_build_filename(trimmed, "milu-deer", "file-status.sock", NULL);
            g_free(trimmed);
            return path;
        }
        g_free(trimmed);
    }

    char *dir_name = g_strdup_printf("milu-deer-%lu", (unsigned long)getuid());
    char *path = g_build_filename(g_get_tmp_dir(), dir_name, "file-status.sock", NULL);
    g_free(dir_name);
    return path;
}

char *milu_status_client_normalize_path(const char *path)
{
    if (path == NULL) {
        return g_strdup("");
    }

    char *canonical = g_canonicalize_filename(path, NULL);
    if (canonical == NULL) {
        return g_strdup("");
    }

    gsize len = strlen(canonical);
    while (len > 1 && canonical[len - 1] == '/') {
        canonical[len - 1] = '\0';
        len--;
    }
    return canonical;
}

gboolean milu_status_client_is_path_under_root(const char *path, const char *root)
{
    if (path == NULL || root == NULL || *path == '\0' || *root == '\0') {
        return FALSE;
    }
    if (g_strcmp0(path, root) == 0) {
        return TRUE;
    }
    if (g_strcmp0(root, "/") == 0) {
        return path[0] == '/';
    }
    gsize root_len = strlen(root);
    return g_str_has_prefix(path, root) && path[root_len] == '/';
}

const char *milu_status_client_emblem_for_code(const char *code)
{
    if (code == NULL) {
        return NULL;
    }
    if (g_ascii_strcasecmp(code, "ROOT_TWO_WAY") == 0) {
        return "milu-deer-root-two-way";
    }
    if (g_ascii_strcasecmp(code, "ROOT_TWO_WAY_CLOUD") == 0) {
        return "milu-deer-root-two-way-cloud";
    }
    if (g_ascii_strcasecmp(code, "ROOT_DOWNLOAD_ONLY") == 0) {
        return "milu-deer-root-download-only";
    }
    if (g_ascii_strcasecmp(code, "ROOT_DOWNLOAD_MIRROR") == 0) {
        return "milu-deer-root-download-mirror";
    }
    if (g_ascii_strcasecmp(code, "ROOT_UPLOAD_ONLY") == 0) {
        return "milu-deer-root-upload-only";
    }
    if (g_ascii_strcasecmp(code, "ROOT_UPLOAD_MIRROR") == 0) {
        return "milu-deer-root-upload-mirror";
    }
    if (g_ascii_strcasecmp(code, "OK") == 0) {
        return "milu-deer-sync-ok";
    }
    if (g_ascii_strcasecmp(code, "CLOUD") == 0) {
        return "milu-deer-sync-cloud";
    }
    if (g_ascii_strcasecmp(code, "PINNED") == 0) {
        return "milu-deer-sync-pinned";
    }
    if (g_ascii_strcasecmp(code, "SYNC") == 0) {
        return "milu-deer-sync-syncing";
    }
    if (g_ascii_strcasecmp(code, "PENDING") == 0) {
        return "milu-deer-sync-pending";
    }
    if (g_ascii_strcasecmp(code, "ERROR") == 0) {
        return "milu-deer-sync-error";
    }
    if (g_ascii_strcasecmp(code, "CONFLICT") == 0) {
        return "milu-deer-sync-conflict";
    }
    if (g_ascii_strcasecmp(code, "PAUSED") == 0) {
        return "milu-deer-sync-paused";
    }
    if (g_ascii_strcasecmp(code, "IGNORE") == 0) {
        return "milu-deer-sync-ignored";
    }
    return NULL;
}

static char *resolve_emblem_list_for_codes(const char *codes_csv)
{
    if (codes_csv == NULL || *codes_csv == '\0') {
        return g_strdup("");
    }
    char **parts = g_strsplit(codes_csv, ",", -1);
    GString *out = g_string_new("");
    for (gsize i = 0; parts[i] != NULL; i++) {
        char *trimmed = g_strstrip(parts[i]);
        const char *emblem = milu_status_client_emblem_for_code(trimmed);
        if (emblem != NULL && *emblem != '\0') {
            if (out->len > 0) {
                g_string_append_c(out, ',');
            }
            g_string_append(out, emblem);
        }
    }
    g_strfreev(parts);
    return g_string_free(out, FALSE);
}

static gboolean on_reconnect_timeout(gpointer user_data)
{
    MiluStatusClient *client = (MiluStatusClient *)user_data;
    try_connect(client);
    return G_SOURCE_CONTINUE;
}

static void schedule_reconnect(MiluStatusClient *client)
{
    if (client->reconnect_source_id == 0) {
        client->reconnect_source_id =
            g_timeout_add_seconds(MILU_RECONNECT_INTERVAL_SECS, on_reconnect_timeout, client);
    }
}

static void stop_reconnect(MiluStatusClient *client)
{
    if (client->reconnect_source_id != 0) {
        g_source_remove(client->reconnect_source_id);
        client->reconnect_source_id = 0;
    }
}

static void clear_write_queue(MiluStatusClient *client)
{
    while (!g_queue_is_empty(client->write_queue)) {
        GBytes *bytes = (GBytes *)g_queue_pop_head(client->write_queue);
        g_bytes_unref(bytes);
    }
    client->write_in_progress = FALSE;
}

static void handle_disconnect(MiluStatusClient *client, gboolean notify)
{
    if (client->cancellable != NULL) {
        g_cancellable_cancel(client->cancellable);
        g_clear_object(&client->cancellable);
    }
    g_clear_object(&client->input);
    client->output = NULL;
    if (client->connection != NULL) {
        g_io_stream_close(G_IO_STREAM(client->connection), NULL, NULL);
        g_clear_object(&client->connection);
    }

    client->connecting = FALSE;
    clear_write_queue(client);
    g_hash_table_remove_all(client->registered_roots);
    g_hash_table_remove_all(client->cache);
    g_hash_table_remove_all(client->in_flight);

    if (notify && client->callbacks.on_disconnected != NULL) {
        client->callbacks.on_disconnected(client->user_data);
    }

    if (notify) {
        schedule_reconnect(client);
    }
}

static void on_write_complete(GObject *source, GAsyncResult *res, gpointer user_data)
{
    MiluStatusClient *client = (MiluStatusClient *)user_data;
    GError *error = NULL;
    gsize bytes_written = 0;
    gboolean ok = g_output_stream_write_all_finish(G_OUTPUT_STREAM(source), res, &bytes_written, &error);

    if (g_error_matches(error, G_IO_ERROR, G_IO_ERROR_CANCELLED)) {
        g_clear_error(&error);
        return;
    }

    if (!g_queue_is_empty(client->write_queue)) {
        GBytes *sent = (GBytes *)g_queue_pop_head(client->write_queue);
        g_bytes_unref(sent);
    }
    client->write_in_progress = FALSE;

    if (!ok) {
        g_clear_error(&error);
        handle_disconnect(client, TRUE);
        return;
    }

    flush_write_queue(client);
}

static void flush_write_queue(MiluStatusClient *client)
{
    if (client->write_in_progress || client->output == NULL || g_queue_is_empty(client->write_queue)) {
        return;
    }
    GBytes *next = (GBytes *)g_queue_peek_head(client->write_queue);
    gsize size = 0;
    gconstpointer data = g_bytes_get_data(next, &size);
    client->write_in_progress = TRUE;
    g_output_stream_write_all_async(client->output,
                                    data,
                                    size,
                                    G_PRIORITY_DEFAULT,
                                    client->cancellable,
                                    on_write_complete,
                                    client);
}

static void send_line(MiluStatusClient *client, const char *line)
{
    if (client->connection == NULL || client->output == NULL || line == NULL) {
        return;
    }
    char *payload = g_strconcat(line, "\n", NULL);
    GBytes *bytes = g_bytes_new_take(payload, strlen(payload));
    g_queue_push_tail(client->write_queue, bytes);
    flush_write_queue(client);
}

static void remove_entries_under_prefix(GHashTable *table, const char *prefix, gboolean include_ancestors)
{
    GHashTableIter iter;
    gpointer key = NULL;
    g_hash_table_iter_init(&iter, table);
    while (g_hash_table_iter_next(&iter, &key, NULL)) {
        const char *entry_path = (const char *)key;
        if (milu_status_client_is_path_under_root(entry_path, prefix)
            || (include_ancestors && milu_status_client_is_path_under_root(prefix, entry_path))) {
            g_hash_table_iter_remove(&iter);
        }
    }
}

static void process_line(MiluStatusClient *client, const char *line)
{
    if (g_str_has_prefix(line, "VERSION:")) {
        return;
    }

    if (g_str_has_prefix(line, "REGISTER_PATH:")) {
        char *root = milu_status_client_normalize_path(line + 14);
        if (*root != '\0') {
            g_hash_table_add(client->registered_roots, g_strdup(root));
            if (client->callbacks.on_root_registered != NULL) {
                client->callbacks.on_root_registered(root, client->user_data);
            }
        }
        g_free(root);
        return;
    }

    if (g_str_has_prefix(line, "UNREGISTER_PATH:")) {
        char *root = milu_status_client_normalize_path(line + 16);
        if (*root != '\0') {
            g_hash_table_remove(client->registered_roots, root);
            remove_entries_under_prefix(client->cache, root, FALSE);
            remove_entries_under_prefix(client->in_flight, root, FALSE);
            if (client->callbacks.on_root_unregistered != NULL) {
                client->callbacks.on_root_unregistered(root, client->user_data);
            }
        }
        g_free(root);
        return;
    }

    if (g_str_has_prefix(line, "UPDATE_VIEW:")) {
        char *dir = milu_status_client_normalize_path(line + 12);
        if (*dir != '\0') {
            remove_entries_under_prefix(client->cache, dir, TRUE);
            remove_entries_under_prefix(client->in_flight, dir, TRUE);
            if (client->callbacks.on_view_invalidated != NULL) {
                client->callbacks.on_view_invalidated(dir, client->user_data);
            }
        }
        g_free(dir);
        return;
    }

    if (g_str_has_prefix(line, "STATUS:")) {
        const char *rest = line + 7;
        const char *sep = strchr(rest, ':');
        if (sep != NULL && sep > rest) {
            char *code = g_strndup(rest, (gsize)(sep - rest));
            char *path = milu_status_client_normalize_path(sep + 1);
            if (*path != '\0') {
                g_hash_table_remove(client->in_flight, path);
                char *emblems_csv = resolve_emblem_list_for_codes(code);
                const char *notify_val = (*emblems_csv != '\0') ? emblems_csv : NULL;
                g_hash_table_replace(client->cache, g_strdup(path), g_strdup(emblems_csv));
                if (client->callbacks.on_status_changed != NULL) {
                    client->callbacks.on_status_changed(path, notify_val, client->user_data);
                }
                g_free(emblems_csv);
            }
            g_free(code);
            g_free(path);
        }
    }
}

static void on_read_line(GObject *source, GAsyncResult *res, gpointer user_data)
{
    MiluStatusClient *client = (MiluStatusClient *)user_data;
    GError *error = NULL;
    gsize len = 0;
    char *line = g_data_input_stream_read_line_finish_utf8(G_DATA_INPUT_STREAM(source), res, &len, &error);

    if (g_error_matches(error, G_IO_ERROR, G_IO_ERROR_CANCELLED)) {
        g_clear_error(&error);
        g_free(line);
        return;
    }

    if (error != NULL || line == NULL) {
        g_clear_error(&error);
        g_free(line);
        handle_disconnect(client, TRUE);
        return;
    }

    if (len > 0 && line[len - 1] == '\r') {
        line[len - 1] = '\0';
    }
    if (*line != '\0') {
        process_line(client, line);
    }
    g_free(line);

    if (client->connection != NULL) {
        start_read_loop(client);
    }
}

static void start_read_loop(MiluStatusClient *client)
{
    if (client->input == NULL) {
        return;
    }
    g_data_input_stream_read_line_async(client->input,
                                        G_PRIORITY_DEFAULT,
                                        client->cancellable,
                                        on_read_line,
                                        client);
}

static void on_connect_finish(GObject *source, GAsyncResult *res, gpointer user_data)
{
    MiluStatusClient *client = (MiluStatusClient *)user_data;
    GError *error = NULL;
    GSocketConnection *conn = g_socket_client_connect_finish(G_SOCKET_CLIENT(source), res, &error);

    if (g_error_matches(error, G_IO_ERROR, G_IO_ERROR_CANCELLED)) {
        g_clear_error(&error);
        return;
    }

    client->connecting = FALSE;

    if (conn == NULL) {
        g_clear_error(&error);
        schedule_reconnect(client);
        return;
    }

    stop_reconnect(client);
    client->connection = conn;
    client->input = g_data_input_stream_new(g_io_stream_get_input_stream(G_IO_STREAM(conn)));
    g_data_input_stream_set_newline_type(client->input, G_DATA_STREAM_NEWLINE_TYPE_LF);
    client->output = g_io_stream_get_output_stream(G_IO_STREAM(conn));

    start_read_loop(client);
    send_line(client, "VERSION");
    send_line(client, "GET_REGISTERED_PATHS");
}

static void try_connect(MiluStatusClient *client)
{
    if (client->connection != NULL || client->connecting) {
        return;
    }

    char *socket_path = milu_status_client_resolve_socket_path();
    if (!g_file_test(socket_path, G_FILE_TEST_EXISTS)) {
        g_free(socket_path);
        schedule_reconnect(client);
        return;
    }

    GSocketAddress *addr = g_unix_socket_address_new(socket_path);
    g_free(socket_path);

    if (client->cancellable == NULL) {
        client->cancellable = g_cancellable_new();
    }
    client->connecting = TRUE;
    g_socket_client_connect_async(client->socket_client,
                                  G_SOCKET_CONNECTABLE(addr),
                                  client->cancellable,
                                  on_connect_finish,
                                  client);
    g_object_unref(addr);
}

MiluStatusClient *milu_status_client_new(const MiluStatusClientCallbacks *callbacks,
                                         gpointer user_data)
{
    MiluStatusClient *client = g_new0(MiluStatusClient, 1);
    if (callbacks != NULL) {
        client->callbacks = *callbacks;
    }
    client->user_data = user_data;
    client->socket_client = g_socket_client_new();
    client->write_queue = g_queue_new();
    client->registered_roots = g_hash_table_new_full(g_str_hash, g_str_equal, g_free, NULL);
    client->cache = g_hash_table_new_full(g_str_hash, g_str_equal, g_free, g_free);
    client->in_flight = g_hash_table_new_full(g_str_hash, g_str_equal, g_free, NULL);

    try_connect(client);
    return client;
}

void milu_status_client_free(MiluStatusClient *client)
{
    if (client == NULL) {
        return;
    }
    stop_reconnect(client);
    handle_disconnect(client, FALSE);
    g_clear_object(&client->socket_client);
    g_queue_free(client->write_queue);
    g_hash_table_unref(client->registered_roots);
    g_hash_table_unref(client->cache);
    g_hash_table_unref(client->in_flight);
    g_free(client);
}

gboolean milu_status_client_is_connected(const MiluStatusClient *client)
{
    return client != NULL && client->connection != NULL;
}

gboolean milu_status_client_is_under_registered_root(const MiluStatusClient *client,
                                                     const char *path)
{
    if (client == NULL || path == NULL || *path == '\0') {
        return FALSE;
    }
    GHashTableIter iter;
    gpointer key = NULL;
    g_hash_table_iter_init(&iter, client->registered_roots);
    while (g_hash_table_iter_next(&iter, &key, NULL)) {
        if (milu_status_client_is_path_under_root(path, (const char *)key)) {
            return TRUE;
        }
    }
    return FALSE;
}

gboolean milu_status_client_lookup_cached(const MiluStatusClient *client,
                                          const char *path,
                                          const char **out_emblem)
{
    if (client == NULL || path == NULL) {
        return FALSE;
    }
    gpointer val = NULL;
    if (!g_hash_table_lookup_extended(client->cache, path, NULL, &val)) {
        return FALSE;
    }
    const char *str = (const char *)val;
    if (out_emblem != NULL) {
        *out_emblem = (str != NULL && *str != '\0') ? str : NULL;
    }
    return TRUE;
}

void milu_status_client_request_status(MiluStatusClient *client, const char *path)
{
    if (client == NULL || path == NULL || *path == '\0' || client->connection == NULL) {
        return;
    }
    if (g_hash_table_contains(client->in_flight, path)) {
        return;
    }
    g_hash_table_add(client->in_flight, g_strdup(path));
    char *cmd = g_strdup_printf("RETRIEVE_FILE_STATUS:%s", path);
    send_line(client, cmd);
    g_free(cmd);
}

void milu_status_client_send_action(MiluStatusClient *client,
                                    const char *action_name,
                                    const char *path)
{
    if (client == NULL || action_name == NULL || path == NULL || *path == '\0'
        || client->connection == NULL) {
        return;
    }
    char *cmd = g_strdup_printf("ACTION_%s:%s", action_name, path);
    send_line(client, cmd);
    g_free(cmd);
}
