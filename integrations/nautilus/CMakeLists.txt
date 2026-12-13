# SPDX-FileCopyrightText: 2026 Milu Deer Contributors
# SPDX-License-Identifier: GPL-3.0-only

cmake_minimum_required(VERSION 3.20)
project(milu_deer_nautilus VERSION 0.1.0 LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)

include(GNUInstallDirs)
include(CTest)

find_package(PkgConfig REQUIRED)
pkg_check_modules(GLIB REQUIRED IMPORTED_TARGET glib-2.0 gobject-2.0 gio-2.0 gio-unix-2.0)
pkg_check_modules(NAUTILUS QUIET IMPORTED_TARGET libnautilus-extension-4)

if(NAUTILUS_FOUND)
    if(NOT DEFINED NAUTILUS_EXTENSION_DIR OR "${NAUTILUS_EXTENSION_DIR}" STREQUAL "")
        pkg_get_variable(NAUTILUS_EXTENSION_DIR libnautilus-extension-4 extensiondir)
    endif()

    add_library(milu-deer-nautilus MODULE
        milu_status_client.c
        milu_nautilus_extension.c
    )
    target_link_libraries(milu-deer-nautilus PRIVATE PkgConfig::GLIB PkgConfig::NAUTILUS)
    target_compile_options(milu-deer-nautilus PRIVATE -Wall -Wextra)

    install(TARGETS milu-deer-nautilus
        LIBRARY DESTINATION "${NAUTILUS_EXTENSION_DIR}"
    )

    install(
        FILES
            ../icons/milu-deer-root-two-way.svg
            ../icons/milu-deer-root-two-way-cloud.svg
            ../icons/milu-deer-root-download-only.svg
            ../icons/milu-deer-root-download-mirror.svg
            ../icons/milu-deer-root-upload-only.svg
            ../icons/milu-deer-root-upload-mirror.svg
            ../icons/milu-deer-sync-ok.svg
            ../icons/milu-deer-sync-cloud.svg
            ../icons/milu-deer-sync-pinned.svg
            ../icons/milu-deer-sync-syncing.svg
            ../icons/milu-deer-sync-pending.svg
            ../icons/milu-deer-sync-error.svg
            ../icons/milu-deer-sync-conflict.svg
            ../icons/milu-deer-sync-paused.svg
            ../icons/milu-deer-sync-ignored.svg
        DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/emblems"
    )
else()
    message(STATUS "libnautilus-extension-4 not found; skipping Nautilus shared module build (tests still enabled).")
endif()

if(BUILD_TESTING)
    add_executable(test_milu_nautilus
        milu_status_client.c
        milu_nautilus_extension.c
        tests/mock_nautilus/mock_nautilus.c
        tests/test_nautilus_extension.c
    )
    target_include_directories(test_milu_nautilus
        PRIVATE
            "${CMAKE_CURRENT_SOURCE_DIR}"
            "${CMAKE_CURRENT_SOURCE_DIR}/tests/mock_nautilus"
    )
    target_link_libraries(test_milu_nautilus PRIVATE PkgConfig::GLIB)
    target_compile_options(test_milu_nautilus PRIVATE -Wall -Wextra -Werror)
    add_test(NAME test_milu_nautilus COMMAND test_milu_nautilus)
endif()
