cmake_minimum_required(VERSION 3.20)
project(UGEEInteropSmoke LANGUAGES C CXX)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

set(UGEE_FFI_INCLUDE_DIR "${CMAKE_CURRENT_LIST_DIR}/include" CACHE PATH "Diretório dos headers C/C++ do UGEE")
set(UGEE_FFI_LIBRARY "" CACHE FILEPATH "Caminho para a biblioteca ugee_ffi compilada pelo Cargo")
option(UGEE_FFI_USE_STATIC_LIBRARY "Compila os clientes C/C++ para ligação estática" ON)

if(NOT UGEE_FFI_LIBRARY)
    message(FATAL_ERROR "Defina UGEE_FFI_LIBRARY apontando para target/release/ugee_ffi (DLL/SO/DYLIB ou biblioteca estática).")
endif()

add_library(ugee_ffi UNKNOWN IMPORTED)
set_target_properties(ugee_ffi PROPERTIES IMPORTED_LOCATION "${UGEE_FFI_LIBRARY}")

add_executable(ugee_c_abi_smoke ../../teste/native/ffi/c_abi_smoke.c)
target_include_directories(ugee_c_abi_smoke PRIVATE "${UGEE_FFI_INCLUDE_DIR}")
target_link_libraries(ugee_c_abi_smoke PRIVATE ugee_ffi)

add_executable(ugee_cpp_raii_smoke ../../teste/native/ffi/cpp_raii_smoke.cpp)
target_include_directories(ugee_cpp_raii_smoke PRIVATE "${UGEE_FFI_INCLUDE_DIR}")
target_link_libraries(ugee_cpp_raii_smoke PRIVATE ugee_ffi)

if(WIN32 AND UGEE_FFI_USE_STATIC_LIBRARY)
    # Dependências de sistema referenciadas pelo Rust std e por crates nativas.
    # Synchronization.lib fornece WaitOnAddress/WakeByAddressSingle/WakeByAddressAll
    # (API-MS-Win-Core-Synch-l1-2-0.dll), usadas pela sincronização do std Rust.
    # Essas importações não são resolvidas apenas por Kernel32.lib em todos os
    # toolchains/SDKs; por isso a biblioteca é explícita no vínculo estático.
    set(UGEE_WINDOWS_SYSTEM_LIBS
        Synchronization
        advapi32 bcrypt crypt32 dbghelp ntdll ole32 secur32 shell32 userenv ws2_32)
    target_link_libraries(ugee_c_abi_smoke PRIVATE ${UGEE_WINDOWS_SYSTEM_LIBS})
    target_link_libraries(ugee_cpp_raii_smoke PRIVATE ${UGEE_WINDOWS_SYSTEM_LIBS})
elseif(UNIX)
    find_package(Threads REQUIRED)
    target_link_libraries(ugee_c_abi_smoke PRIVATE ${CMAKE_DL_LIBS} Threads::Threads m)
    target_link_libraries(ugee_cpp_raii_smoke PRIVATE ${CMAKE_DL_LIBS} Threads::Threads m)
    if(NOT APPLE)
        target_link_libraries(ugee_c_abi_smoke PRIVATE rt util)
        target_link_libraries(ugee_cpp_raii_smoke PRIVATE rt util)
    endif()
endif()

if(UGEE_FFI_USE_STATIC_LIBRARY)
    target_compile_definitions(ugee_c_abi_smoke PRIVATE UGEE_STATIC)
    target_compile_definitions(ugee_cpp_raii_smoke PRIVATE UGEE_STATIC)
endif()

enable_testing()
add_test(NAME ugee_c_abi_smoke COMMAND ugee_c_abi_smoke)
add_test(NAME ugee_cpp_raii_smoke COMMAND ugee_cpp_raii_smoke)
