cmake_minimum_required(VERSION 3.20)
project(ugee_stella_evolution_proxy LANGUAGES CXX)

add_library(ugee_stella_evolution_libretro SHARED ugee_stella_proxy.cpp)
target_compile_features(ugee_stella_evolution_libretro PRIVATE cxx_std_17)
target_include_directories(ugee_stella_evolution_libretro PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})
if(MSVC)
  target_compile_options(ugee_stella_evolution_libretro PRIVATE /O2 /EHsc /W4)
else()
  target_compile_options(ugee_stella_evolution_libretro PRIVATE -O2 -Wall -Wextra -Wpedantic)
  target_link_libraries(ugee_stella_evolution_libretro PRIVATE dl)
endif()
set_target_properties(ugee_stella_evolution_libretro PROPERTIES PREFIX "" OUTPUT_NAME "ugee_stella_evolution_libretro")

# A mock Libretro core and host are built only on Unix for deterministic CI.
# Windows users build the production proxy with Build-UGEE-Stella-Evolution-Proxy.ps1.
include(CTest)
if(BUILD_TESTING AND UNIX)
  set(CMAKE_RUNTIME_OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR})
  set(CMAKE_LIBRARY_OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR})
  add_library(stella_libretro SHARED
    ${CMAKE_CURRENT_SOURCE_DIR}/../../../teste/native/mock_stella_core.cpp)
  set_target_properties(stella_libretro PROPERTIES PREFIX "" OUTPUT_NAME "stella_libretro")
  add_executable(proxy_host_test
    ${CMAKE_CURRENT_SOURCE_DIR}/../../../teste/native/proxy_host_test.cpp)
  target_compile_features(proxy_host_test PRIVATE cxx_std_17)
  target_link_libraries(proxy_host_test PRIVATE dl)
  add_test(NAME ugee_stella_proxy_callback
    COMMAND proxy_host_test $<TARGET_FILE:ugee_stella_evolution_libretro>)
  # O teste nativo usa a captura real e os assets Enduro; sem estas variáveis
  # o proxy faz passthrough do frame original, o que não testa o compositor.
  get_filename_component(UGEE_ATARI2600_DIR "${CMAKE_CURRENT_SOURCE_DIR}/.." ABSOLUTE)
  set(UGEE_ENDURO_DIR "${UGEE_ATARI2600_DIR}/evolution/enduro")
  set_tests_properties(ugee_stella_proxy_callback PROPERTIES
    ENVIRONMENT "UGEE_TEST_FRAME=${UGEE_ENDURO_DIR}/live/testdata/enduro-capture.png;UGEE_ENDURO_ASSETS=${UGEE_ENDURO_DIR}/live/assets;UGEE_TEST_FRAMES=3")

  # Testes de teclado: simulam eventos KEYDOWN/KEYUP reais pelo callback
  # RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK, sem injetar valores falsos de D-pad.
  set(UGEE_TEST_INPUT_REPORT "${CMAKE_CURRENT_BINARY_DIR}/keyboard-input-report.txt")
  set(UGEE_KEY_SEQUENCE_LEFT "none,left,left,left,left,left,left,left,left,left,left,left")
  set(UGEE_KEY_SEQUENCE_RIGHT "none,right,right,right,right,right,right,right,right,right,right,right")
  set(UGEE_KEY_SEQUENCE_Z "z")
  foreach(KEY_CASE IN ITEMS left right z)
    add_test(NAME "ugee_stella_keyboard_${KEY_CASE}"
      COMMAND proxy_host_test $<TARGET_FILE:ugee_stella_evolution_libretro>)
    if(KEY_CASE STREQUAL "left")
      set(KEY_SEQUENCE "${UGEE_KEY_SEQUENCE_LEFT}")
      set(EXPECTED_INPUT "left=1 right=0 fire=0")
      set(KEY_FRAMES 12)
    elseif(KEY_CASE STREQUAL "right")
      set(KEY_SEQUENCE "${UGEE_KEY_SEQUENCE_RIGHT}")
      set(EXPECTED_INPUT "left=0 right=1 fire=0")
      set(KEY_FRAMES 12)
    else()
      set(KEY_SEQUENCE "${UGEE_KEY_SEQUENCE_Z}")
      set(EXPECTED_INPUT "left=0 right=0 fire=1")
      set(KEY_FRAMES 1)
    endif()
    set_tests_properties("ugee_stella_keyboard_${KEY_CASE}" PROPERTIES
      ENVIRONMENT "UGEE_TEST_FRAME=${UGEE_ENDURO_DIR}/live/testdata/enduro-capture.png;UGEE_ENDURO_ASSETS=${UGEE_ENDURO_DIR}/live/assets;UGEE_TEST_FRAMES=${KEY_FRAMES};UGEE_TEST_INPUT_MODE=keyboard;UGEE_TEST_KEY_SEQUENCE=${KEY_SEQUENCE};UGEE_TEST_INPUT_REPORT=${UGEE_TEST_INPUT_REPORT};UGEE_TEST_EXPECT_INPUT=${EXPECTED_INPUT}")
  endforeach()

  # Fallbacks que reproduzem o comportamento real de frontends RetroArch:
  # consulta do teclado bruto e consulta do D-pad já mapeado no RetroPad.
  foreach(INPUT_MODE IN ITEMS keyboard_poll mapped_joypad)
    foreach(KEY_CASE IN ITEMS left right)
      add_test(NAME "ugee_stella_${INPUT_MODE}_${KEY_CASE}"
        COMMAND proxy_host_test $<TARGET_FILE:ugee_stella_evolution_libretro>)
      if(KEY_CASE STREQUAL "left")
        set(KEY_SEQUENCE "none,left,left,left,left,left,left,left,left,left,left,left")
        set(EXPECTED_INPUT "left=1 right=0 fire=0")
      else()
        set(KEY_SEQUENCE "none,right,right,right,right,right,right,right,right,right,right,right")
        set(EXPECTED_INPUT "left=0 right=1 fire=0")
      endif()
      set_tests_properties("ugee_stella_${INPUT_MODE}_${KEY_CASE}" PROPERTIES
        ENVIRONMENT "UGEE_TEST_FRAME=${UGEE_ENDURO_DIR}/live/testdata/enduro-capture.png;UGEE_ENDURO_ASSETS=${UGEE_ENDURO_DIR}/live/assets;UGEE_TEST_FRAMES=12;UGEE_TEST_INPUT_MODE=${INPUT_MODE};UGEE_TEST_KEY_SEQUENCE=${KEY_SEQUENCE};UGEE_TEST_INPUT_REPORT=${UGEE_TEST_INPUT_REPORT};UGEE_TEST_EXPECT_INPUT=${EXPECTED_INPUT}")
    endforeach()
  endforeach()
endif()
