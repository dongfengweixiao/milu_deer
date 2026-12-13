# SPDX-FileCopyrightText: 2026 Milu Deer Contributors
# SPDX-License-Identifier: GPL-3.0-only

project(
    'milu-deer-nautilus',
    'c',
    version: '0.1.0',
    license: 'GPL-3.0-only',
    default_options: ['c_std=c11', 'warning_level=2'],
)

glib_dep = dependency('glib-2.0', version: '>= 2.72')
gobject_dep = dependency('gobject-2.0', version: '>= 2.72')
gio_dep = dependency('gio-2.0', version: '>= 2.72')
gio_unix_dep = dependency('gio-unix-2.0', version: '>= 2.72')
nautilus_dep = dependency('libnautilus-extension-4', required: get_option('require_nautilus'))

icon_files = files(
    '../icons/milu-deer-root-two-way.svg',
    '../icons/milu-deer-root-two-way-cloud.svg',
    '../icons/milu-deer-root-download-only.svg',
    '../icons/milu-deer-root-download-mirror.svg',
    '../icons/milu-deer-root-upload-only.svg',
    '../icons/milu-deer-root-upload-mirror.svg',
    '../icons/milu-deer-sync-ok.svg',
    '../icons/milu-deer-sync-cloud.svg',
    '../icons/milu-deer-sync-pinned.svg',
    '../icons/milu-deer-sync-syncing.svg',
    '../icons/milu-deer-sync-pending.svg',
    '../icons/milu-deer-sync-error.svg',
    '../icons/milu-deer-sync-conflict.svg',
    '../icons/milu-deer-sync-paused.svg',
    '../icons/milu-deer-sync-ignored.svg',
)

if nautilus_dep.found()
    ext_dir = get_option('extensiondir')
    if ext_dir == ''
        ext_dir = nautilus_dep.get_variable(pkgconfig: 'extensiondir')
    endif

    shared_module(
        'milu-deer-nautilus',
        sources: [
            'milu_status_client.c',
            'milu_nautilus_extension.c',
        ],
        dependencies: [glib_dep, gobject_dep, gio_dep, gio_unix_dep, nautilus_dep],
        install: true,
        install_dir: ext_dir,
    )

    install_data(
        icon_files,
        install_dir: join_paths(get_option('datadir'), 'icons', 'hicolor', 'scalable', 'emblems'),
    )
else
    message('libnautilus-extension-4 not found; skipping shared module build (unit tests still enabled).')
endif

test_exe = executable(
    'test_milu_nautilus',
    sources: [
        'milu_status_client.c',
        'milu_nautilus_extension.c',
        'tests/mock_nautilus/mock_nautilus.c',
        'tests/test_nautilus_extension.c',
    ],
    include_directories: include_directories('.', 'tests/mock_nautilus'),
    dependencies: [glib_dep, gobject_dep, gio_dep, gio_unix_dep],
)

test('milu_nautilus_extension', test_exe)
