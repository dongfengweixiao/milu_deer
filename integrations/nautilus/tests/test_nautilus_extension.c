/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 */

#include "milu_nautilus_extension.h"
#include "milu_status_client.h"

#include <gio/gio.h>
#include <gio/gunixsocketaddress.h>
#include <glib/gstdio.h>

#include <string.h>

typedef struct {
    GSocketService *service;
    GSocketConnection *peer;
    GDataInputStream *input;
    GOutputStream *output;
    char *root_path;
    char *file_path;
} MockStatusServer;

typedef struct {
    guint invoke_count;
    NautilusOperationResult last_result;
} CompletionState;

static void pump_main_loop_until(gboolean (*cond)(gpointer), gpointer data, guint timeout_ms)
{
    gint64 deadline = g_get_monotonic_time() + (gint64)timeout_ms * 1000;
    while (!cond(data) && g_get_monotonic_time() < deadline) {
        g_main_context_iteration(NULL, FALSE);
        g_usleep(5000);
    }
}

static void server_send_line(MockStatusServer *srv, const char *line)
{
    g_assert_nonnull(srv->output);
    char *payload = g_strconcat(line, "\n", NULL);
    gsize written = 0;
    GError *err = NULL;
    gboolean ok = g_output_stream_write_all(srv->output, payload, strlen(payload), &written, NULL, &err);
    g_assert_no_error(err);
    g_assert_true(ok);
    g_free(payload);
}

static void server_start_read(MockStatusServer *srv);

static void on_server_line(GObject *source, GAsyncResult *res, gpointer user_data)
{
    MockStatusServer *srv = (MockStatusServer *)user_data;
    GError *err = NULL;
    gsize len = 0;
    char *line = g_data_input_stream_read_line_finish_utf8(G_DATA_INPUT_STREAM(source), res, &len, &err);
    if (err != NULL || line == NULL) {
        g_clear_error(&err);
        g_free(line);
        return;
    }

    if (g_strcmp0(line, "VERSION") == 0) {
        server_send_line(srv, "VERSION:1.0:milu-deer");
    } else if (g_strcmp0(line, "GET_REGISTERED_PATHS") == 0) {
        char *msg = g_strdup_printf("REGISTER_PATH:%s", srv->root_path);
        server_send_line(srv, msg);
        g_free(msg);
    } else if (g_str_has_prefix(line, "RETRIEVE_FILE_STATUS:")) {
        const char *path = line + 21;
        if (g_strcmp0(path, srv->file_path) == 0) {
            char *msg = g_strdup_printf("STATUS:SYNC:%s", srv->file_path);
            server_send_line(srv, msg);
            g_free(msg);
        } else if (g_strcmp0(path, srv->root_path) == 0) {
            char *msg = g_strdup_printf("STATUS:ROOT_UPLOAD_MIRROR,SYNC:%s", srv->root_path);
            server_send_line(srv, msg);
            g_free(msg);
        } else {
            char *msg = g_strdup_printf("STATUS:NOP:%s", path);
            server_send_line(srv, msg);
            g_free(msg);
        }
    }

    g_free(line);
    server_start_read(srv);
}

static void server_start_read(MockStatusServer *srv)
{
    g_data_input_stream_read_line_async(srv->input,
                                        G_PRIORITY_DEFAULT,
                                        NULL,
                                        on_server_line,
                                        srv);
}

static gboolean on_incoming_connection(GSocketService *service,
                                       GSocketConnection *connection,
                                       GObject *source_object,
                                       gpointer user_data)
{
    (void)service;
    (void)source_object;
    MockStatusServer *srv = (MockStatusServer *)user_data;
    g_clear_object(&srv->peer);
    g_clear_object(&srv->input);

    srv->peer = g_object_ref(connection);
    srv->input = g_data_input_stream_new(g_io_stream_get_input_stream(G_IO_STREAM(connection)));
    srv->output = g_io_stream_get_output_stream(G_IO_STREAM(connection));
    server_start_read(srv);
    return TRUE;
}

static void on_update_complete_cb(NautilusInfoProvider *provider,
                                  NautilusOperationHandle *handle,
                                  NautilusOperationResult result,
                                  gpointer user_data)
{
    (void)provider;
    (void)handle;
    CompletionState *state = (CompletionState *)user_data;
    state->invoke_count++;
    state->last_result = result;
}

static gboolean cond_peer_connected(gpointer data)
{
    MockStatusServer *srv = (MockStatusServer *)data;
    return srv->peer != NULL;
}

static gboolean cond_completion_fired(gpointer data)
{
    CompletionState *state = (CompletionState *)data;
    return state->invoke_count > 0;
}

static gboolean cond_file_invalidated(gpointer data)
{
    NautilusFileInfo *file = (NautilusFileInfo *)data;
    return mock_nautilus_file_info_invalidation_count(file) > 0;
}

static gboolean cond_file_invalidated_twice(gpointer data)
{
    NautilusFileInfo *file = (NautilusFileInfo *)data;
    return mock_nautilus_file_info_invalidation_count(file) >= 2;
}

static void test_nautilus_two_way_lifecycle(void)
{
    GError *err = NULL;
    char *tmp_dir = g_dir_make_tmp("milu_nautilus_test_XXXXXX", &err);
    g_assert_no_error(err);
    g_assert_nonnull(tmp_dir);

    char *sock_path = g_build_filename(tmp_dir, "file-status.sock", NULL);
    g_setenv("MILU_DEER_STATUS_SOCKET", sock_path, TRUE);

    MockStatusServer srv = {0};
    srv.root_path = g_build_filename(tmp_dir, "TwoWayRoot", NULL);
    srv.file_path = g_build_filename(srv.root_path, "report.txt", NULL);
    srv.service = g_socket_service_new();

    GSocketAddress *addr = g_unix_socket_address_new(sock_path);
    gboolean added = g_socket_listener_add_address(G_SOCKET_LISTENER(srv.service),
                                                   addr,
                                                   G_SOCKET_TYPE_STREAM,
                                                   G_SOCKET_PROTOCOL_DEFAULT,
                                                   NULL,
                                                   NULL,
                                                   &err);
    g_assert_no_error(err);
    g_assert_true(added);
    g_object_unref(addr);

    g_signal_connect(srv.service, "incoming", G_CALLBACK(on_incoming_connection), &srv);
    g_socket_service_start(srv.service);

    /* Initialize Nautilus dynamic module */
    GTypeModule *module = mock_nautilus_type_module_new();
    nautilus_module_initialize(module);

    const GType *types = NULL;
    int num_types = 0;
    nautilus_module_list_types(&types, &num_types);
    g_assert_cmpint(num_types, ==, 1);
    g_assert_true(g_type_is_a(types[0], NAUTILUS_TYPE_INFO_PROVIDER));

    NautilusInfoProvider *provider = NAUTILUS_INFO_PROVIDER(g_object_new(types[0], NULL));
    NautilusInfoProviderInterface *iface =
        G_TYPE_INSTANCE_GET_INTERFACE(provider, NAUTILUS_TYPE_INFO_PROVIDER, NautilusInfoProviderInterface);

    /* Wait for client to connect & receive REGISTER_PATH */
    pump_main_loop_until(cond_peer_connected, &srv, 3000);
    g_assert_nonnull(srv.peer);
    for (int i = 0; i < 20; i++) {
        g_main_context_iteration(NULL, FALSE);
        g_usleep(5000);
    }

    /* 1. Async fetch for file inside TwoWayRoot */
    NautilusFileInfo *file = mock_nautilus_file_info_new(srv.file_path);
    CompletionState comp = {0};
    GClosure *closure = g_cclosure_new(G_CALLBACK(on_update_complete_cb), &comp, NULL);
    g_closure_set_marshal(closure, g_cclosure_marshal_generic);

    NautilusOperationHandle *handle = NULL;
    NautilusOperationResult res = iface->update_file_info(provider, file, closure, &handle);
    g_assert_cmpint(res, ==, NAUTILUS_OPERATION_IN_PROGRESS);
    g_assert_nonnull(handle);

    pump_main_loop_until(cond_completion_fired, &comp, 3000);
    g_assert_cmpuint(comp.invoke_count, ==, 1);
    g_assert_cmpint(comp.last_result, ==, NAUTILUS_OPERATION_COMPLETE);
    g_assert_cmpstr(mock_nautilus_file_info_last_emblem(file), ==, "milu-deer-sync-syncing");

    /* 2. Live server push STATUS:OK invalidates file info, then next update_file_info hits cache */
    char *ok_msg = g_strdup_printf("STATUS:OK:%s", srv.file_path);
    server_send_line(&srv, ok_msg);
    g_free(ok_msg);

    pump_main_loop_until(cond_file_invalidated, file, 3000);
    g_assert_cmpuint(mock_nautilus_file_info_invalidation_count(file), ==, 1);

    mock_nautilus_file_info_reset_emblems(file);
    res = iface->update_file_info(provider, file, closure, &handle);
    g_assert_cmpint(res, ==, NAUTILUS_OPERATION_COMPLETE);
    g_assert_cmpstr(mock_nautilus_file_info_last_emblem(file), ==, "milu-deer-sync-ok");

    /* 2.5 Root folder receives multi-emblem badges (mode + live syncing state) */
    NautilusFileInfo *root_file = mock_nautilus_file_info_new(srv.root_path);
    CompletionState root_comp = {0};
    GClosure *root_closure = g_cclosure_new(G_CALLBACK(on_update_complete_cb), &root_comp, NULL);
    g_closure_set_marshal(root_closure, g_cclosure_marshal_generic);

    res = iface->update_file_info(provider, root_file, root_closure, &handle);
    if (res == NAUTILUS_OPERATION_IN_PROGRESS) {
        pump_main_loop_until(cond_completion_fired, &root_comp, 3000);
        g_assert_cmpuint(root_comp.invoke_count, ==, 1);
    }
    g_assert_cmpuint(mock_nautilus_file_info_emblem_count(root_file), ==, 2);
    g_assert_cmpstr(mock_nautilus_file_info_emblem_at(root_file, 0), ==, "milu-deer-root-upload-mirror");
    g_assert_cmpstr(mock_nautilus_file_info_emblem_at(root_file, 1), ==, "milu-deer-sync-syncing");
    g_closure_unref(root_closure);
    g_object_unref(root_file);

    /* 3. Unrelated path returns COMPLETE immediately with no emblem */
    char *outside_path = g_build_filename(tmp_dir, "OtherDir", "x.txt", NULL);
    NautilusFileInfo *outside_file = mock_nautilus_file_info_new(outside_path);
    res = iface->update_file_info(provider, outside_file, closure, &handle);
    g_assert_cmpint(res, ==, NAUTILUS_OPERATION_COMPLETE);
    g_assert_null(mock_nautilus_file_info_last_emblem(outside_file));
    g_object_unref(outside_file);
    g_free(outside_path);

    /* 4. UNREGISTER_PATH invalidates file so emblem disappears */
    char *unreg_msg = g_strdup_printf("UNREGISTER_PATH:%s", srv.root_path);
    server_send_line(&srv, unreg_msg);
    g_free(unreg_msg);

    pump_main_loop_until(cond_file_invalidated_twice, file, 3000);
    g_assert_cmpuint(mock_nautilus_file_info_invalidation_count(file), >=, 2);

    mock_nautilus_file_info_reset_emblems(file);
    res = iface->update_file_info(provider, file, closure, &handle);
    g_assert_cmpint(res, ==, NAUTILUS_OPERATION_COMPLETE);
    g_assert_null(mock_nautilus_file_info_last_emblem(file));

    /* Cleanup */
    g_closure_unref(closure);
    g_object_unref(file);
    g_object_unref(provider);
    nautilus_module_shutdown();
    g_type_module_unuse(module);

    g_socket_service_stop(srv.service);
    g_clear_object(&srv.input);
    g_clear_object(&srv.peer);
    g_clear_object(&srv.service);
    g_free(srv.root_path);
    g_free(srv.file_path);

    g_unlink(sock_path);
    g_rmdir(tmp_dir);
    g_free(sock_path);
    g_free(tmp_dir);
}

int main(int argc, char **argv)
{
    g_test_init(&argc, &argv, NULL);
    g_test_add_func("/milu/nautilus/two_way_lifecycle", test_nautilus_two_way_lifecycle);
    return g_test_run();
}
