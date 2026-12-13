# SPDX-FileCopyrightText: 2026 Milu Deer Contributors
# SPDX-License-Identifier: GPL-3.0-only

cmake_minimum_required(VERSION 3.20)
project(milu_deer_dolphin_overlay VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(ECM 6.0.0 REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${ECM_MODULE_PATH})

include(KDEInstallDirs6)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)
include(CTest)

find_package(Qt6 REQUIRED COMPONENTS Core Gui Widgets Network)
find_package(KF6 REQUIRED COMPONENTS CoreAddons KIO)

kcoreaddons_add_plugin(miludeeroverlayplugin
    SOURCES
        miludeeroverlayplugin.cpp
        miludeeroverlayplugin.h
    INSTALL_NAMESPACE "kf6/overlayicon"
)

target_link_libraries(miludeeroverlayplugin
    PRIVATE
        Qt6::Core
        Qt6::Gui
        Qt6::Network
        KF6::KIOCore
)

kcoreaddons_add_plugin(miludeercloudactions
    SOURCES
        miludeercloudactions.cpp
        miludeercloudactions.h
    INSTALL_NAMESPACE "kf6/kfileitemaction"
)

target_link_libraries(miludeercloudactions
    PRIVATE
        Qt6::Core
        Qt6::Gui
        Qt6::Widgets
        Qt6::Network
        KF6::CoreAddons
        KF6::KIOCore
        KF6::KIOWidgets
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
    DESTINATION "${KDE_INSTALL_ICONDIR}/hicolor/scalable/emblems"
)

if(BUILD_TESTING)
    find_package(Qt6 QUIET COMPONENTS Test)
    if(Qt6Test_FOUND)
        add_executable(test_miludeeroverlayplugin tests/test_overlay_plugin.cpp)
        target_link_libraries(test_miludeeroverlayplugin
            PRIVATE
                Qt6::Core
                Qt6::Gui
                Qt6::Network
                Qt6::Test
                KF6::KIOCore
        )
        target_compile_definitions(test_miludeeroverlayplugin
            PRIVATE
                MILU_DEER_PLUGIN_PATH="$<TARGET_FILE:miludeeroverlayplugin>"
        )
        add_dependencies(test_miludeeroverlayplugin miludeeroverlayplugin)
        add_test(NAME test_miludeeroverlayplugin COMMAND test_miludeeroverlayplugin)
        set_tests_properties(test_miludeeroverlayplugin PROPERTIES
            ENVIRONMENT "QT_QPA_PLATFORM=offscreen"
        )
    endif()
endif()
