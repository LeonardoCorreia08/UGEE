#ifndef UGEE_UGEE_H
#define UGEE_UGEE_H

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32) && !defined(UGEE_STATIC)
#  if defined(UGEE_BUILD_DLL)
#    define UGEE_API __declspec(dllexport)
#  else
#    define UGEE_API __declspec(dllimport)
#  endif
#else
#  define UGEE_API
#endif

#if defined(_WIN32)
#  define UGEE_CALL __cdecl
#else
#  define UGEE_CALL
#endif

#ifdef __cplusplus
extern "C" {
#endif

typedef struct UgeeEngine UgeeEngine;
typedef struct UgeeProgram UgeeProgram;
typedef uint32_t UgeeStatus;

enum {
    UGEE_ABI_VERSION = 1,
    UGEE_DEFAULT_MAX_INPUT_BYTES = 1073741824u,

    UGEE_STATUS_OK = 0,
    UGEE_STATUS_INVALID_ARGUMENT = 1,
    UGEE_STATUS_ABI_MISMATCH = 2,
    UGEE_STATUS_BUFFER_TOO_SMALL = 3,
    UGEE_STATUS_IO_ERROR = 4,
    UGEE_STATUS_OPERATION_FAILED = 5,
    UGEE_STATUS_UNSUPPORTED = 6,
    UGEE_STATUS_CALLBACK_ERROR = 7,
    UGEE_STATUS_INTERNAL_PANIC = 255,

    UGEE_TARGET_SNES = 1,
    UGEE_TARGET_PSX = 2,
    UGEE_TARGET_ATARI2600 = 3,

    UGEE_HOST_ABI_AUTO = 0,
    UGEE_HOST_ABI_WINDOWS_X64 = 1,
    UGEE_HOST_ABI_SYSTEM_V = 2,

    UGEE_DISPATCH_FALLBACK_REQUIRED = 1,
    UGEE_DISPATCH_BLOCK_NOT_FOUND = 2,
    UGEE_DISPATCH_BLOCK_LIMIT_REACHED = 3
};

#define UGEE_CAP_C_ABI                (UINT64_C(1) << 0)
#define UGEE_CAP_CPP_WRAPPER          (UINT64_C(1) << 1)
#define UGEE_CAP_BINARY_INSPECTION    (UINT64_C(1) << 2)
#define UGEE_CAP_ANALYSIS             (UINT64_C(1) << 3)
#define UGEE_CAP_RECOMPILATION        (UINT64_C(1) << 4)
#define UGEE_CAP_NATIVE_DISPATCH      (UINT64_C(1) << 5)
#define UGEE_CAP_HARDWARE_CALLBACKS   (UINT64_C(1) << 6)
#define UGEE_CAP_LAUNCH_PREPARATION   (UINT64_C(1) << 7)

#define UGEE_GUEST_REGISTER_COUNT 40u
#define UGEE_MAX_INPUT_BYTES UINT64_C(4294967296)

typedef struct UgeeEngineOptions {
    uint32_t struct_size;
    uint32_t abi_version;
    uint64_t max_input_bytes;
    uint64_t reserved;
} UgeeEngineOptions;

typedef struct UgeeAbiInfo {
    uint32_t struct_size;
    uint32_t abi_version;
    uint32_t pointer_width_bits;
    uint32_t host_os;       /* 0=other, 1=Windows, 2=Linux, 3=macOS */
    uint32_t host_arch;     /* 0=other, 1=x86-64, 2=AArch64, 3=x86 */
    uint32_t endianness;    /* 1=little, 2=big */
    uint32_t reserved;
    uint64_t capabilities;
} UgeeAbiInfo;

typedef int32_t (UGEE_CALL *UgeeBusReadFn)(
    void *user_data, uint32_t address, uint8_t width_bits, uint64_t *out_value);
typedef int32_t (UGEE_CALL *UgeeBusWriteFn)(
    void *user_data, uint32_t address, uint8_t width_bits, uint64_t value);

typedef struct UgeeHardwareCallbacks {
    uint32_t struct_size;
    uint32_t abi_version;
    void *user_data;
    UgeeBusReadFn read;
    UgeeBusWriteFn write;
} UgeeHardwareCallbacks;

typedef struct UgeeDispatchResult {
    uint32_t struct_size;
    uint32_t abi_version;
    uint32_t status;
    uint64_t pc;
    uint32_t block_id;
    uint32_t reserved;
    uint64_t blocks_executed;
    char message[256];
} UgeeDispatchResult;

/* Versão e propriedades da ABI. */
UGEE_API uint32_t UGEE_CALL ugee_abi_version(void);
UGEE_API UgeeStatus UGEE_CALL ugee_get_abi_info(UgeeAbiInfo *output);

/* Engine de análise e recompilação. */
UGEE_API UgeeStatus UGEE_CALL ugee_engine_create(
    const UgeeEngineOptions *options, UgeeEngine **output);
UGEE_API void UGEE_CALL ugee_engine_destroy(UgeeEngine *handle);
UGEE_API UgeeStatus UGEE_CALL ugee_engine_last_error(
    UgeeEngine *handle, char *output, size_t output_capacity, size_t *required);

/*
 * Saídas JSON usam buffer do chamador. Na primeira chamada passe output=NULL,
 * output_capacity=0 para consultar o tamanho. BUFFER_TOO_SMALL informa `required`.
 * O texto retornado NÃO inclui terminador NUL; use exatamente `required` bytes.
 * `required` e o buffer de saída devem apontar para regiões válidas e não sobrepostas.
 * Buffers de entrada devem permanecer válidos e não podem se sobrepor a saídas graváveis.
 */
UGEE_API UgeeStatus UGEE_CALL ugee_engine_inspect_file(
    UgeeEngine *handle, const char *path_utf8,
    char *output, size_t output_capacity, size_t *required);
UGEE_API UgeeStatus UGEE_CALL ugee_engine_inspect_bytes(
    UgeeEngine *handle, const char *file_name_utf8,
    const uint8_t *data, size_t data_length,
    char *output, size_t output_capacity, size_t *required);
UGEE_API UgeeStatus UGEE_CALL ugee_engine_analyze_file(
    UgeeEngine *handle, const char *path_utf8, uint32_t target,
    char *output, size_t output_capacity, size_t *required);
UGEE_API UgeeStatus UGEE_CALL ugee_engine_analyze_bytes(
    UgeeEngine *handle, const char *file_name_utf8,
    const uint8_t *data, size_t data_length, uint32_t target,
    char *output, size_t output_capacity, size_t *required);
UGEE_API UgeeStatus UGEE_CALL ugee_engine_recompile_file(
    UgeeEngine *handle, const char *source_path_utf8,
    const char *output_directory_utf8, uint32_t target, uint32_t host_abi,
    char *output, size_t output_capacity, size_t *required);

/* Adaptação do LaunchRuntime. Apenas prepara; não cria processos. */
UGEE_API UgeeStatus UGEE_CALL ugee_engine_prepare_launch(
    UgeeEngine *handle, const char *launch_plan_json,
    const char *runtime_bindings_json,
    char *output, size_t output_capacity, size_t *required);

/* API de barramento/MMIO fornecida pelo host (C, C++ ou runtime externo).
 * Mantenha user_data válido enquanto qualquer callback em andamento puder usá-lo.
 * Antes de liberar user_data após desconectar, sincronize com despachos concorrentes.
 */
UGEE_API UgeeStatus UGEE_CALL ugee_engine_set_hardware_callbacks(
    UgeeEngine *handle, const UgeeHardwareCallbacks *callbacks);
UGEE_API UgeeStatus UGEE_CALL ugee_engine_hardware_read(
    UgeeEngine *handle, uint32_t address, uint8_t width_bits, uint64_t *output);
UGEE_API UgeeStatus UGEE_CALL ugee_engine_hardware_write(
    UgeeEngine *handle, uint32_t address, uint8_t width_bits, uint64_t value);

/* Runtime de blocos nativos empacotados. */
UGEE_API UgeeStatus UGEE_CALL ugee_program_load(
    const char *package_directory_utf8, UgeeProgram **output);
UGEE_API void UGEE_CALL ugee_program_destroy(UgeeProgram *handle);
UGEE_API UgeeStatus UGEE_CALL ugee_program_last_error(
    UgeeProgram *handle, char *output, size_t output_capacity, size_t *required);
UGEE_API UgeeStatus UGEE_CALL ugee_program_set_hardware_callbacks(
    UgeeProgram *handle, const UgeeHardwareCallbacks *callbacks);
UGEE_API UgeeStatus UGEE_CALL ugee_program_dispatch(
    UgeeProgram *handle, uint64_t *registers, size_t register_count,
    uint64_t start_pc, uint64_t max_blocks, UgeeDispatchResult *output);

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /* UGEE_UGEE_H */
