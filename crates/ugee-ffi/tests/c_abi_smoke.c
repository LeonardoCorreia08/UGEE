#include "ugee/ugee.h"

#include <stdint.h>

#if UINTPTR_MAX == UINT64_MAX
_Static_assert(sizeof(UgeeEngineOptions) == 24u, "UgeeEngineOptions ABI layout changed");
_Static_assert(sizeof(UgeeAbiInfo) == 40u, "UgeeAbiInfo ABI layout changed");
_Static_assert(sizeof(UgeeHardwareCallbacks) == 32u, "UgeeHardwareCallbacks ABI layout changed");
_Static_assert(sizeof(UgeeDispatchResult) == 296u, "UgeeDispatchResult ABI layout changed");
#endif

static int32_t UGEE_CALL mock_read(void *user_data, uint32_t address, uint8_t width_bits, uint64_t *out_value) {
    if (user_data == NULL || out_value == NULL || width_bits != 32u) {
        return 1;
    }
    *out_value = *(const uint64_t *)user_data + (uint64_t)address;
    return 0;
}

static int32_t UGEE_CALL mock_write(void *user_data, uint32_t address, uint8_t width_bits, uint64_t value) {
    (void)address;
    if (user_data == NULL || width_bits != 32u) {
        return 1;
    }
    *(uint64_t *)user_data = value;
    return 0;
}

int main(void) {
    UgeeEngineOptions options = {0};
    UgeeAbiInfo abi = {0};
    UgeeHardwareCallbacks callbacks = {0};
    UgeeEngine *engine = NULL;
    uint64_t hardware_value = 0;
    uint64_t mock_register = UINT64_C(0x1000);

    options.struct_size = (uint32_t)sizeof(options);
    options.abi_version = UGEE_ABI_VERSION;
    options.max_input_bytes = UGEE_DEFAULT_MAX_INPUT_BYTES;
    if (ugee_engine_create(&options, &engine) != UGEE_STATUS_OK) {
        return 1;
    }

    abi.struct_size = (uint32_t)sizeof(abi);
    if (ugee_get_abi_info(&abi) != UGEE_STATUS_OK || abi.abi_version != UGEE_ABI_VERSION) {
        ugee_engine_destroy(engine);
        return 2;
    }

    callbacks.struct_size = (uint32_t)sizeof(callbacks);
    callbacks.abi_version = UGEE_ABI_VERSION;
    callbacks.user_data = &mock_register;
    callbacks.read = mock_read;
    callbacks.write = mock_write;
    if (ugee_engine_set_hardware_callbacks(engine, &callbacks) != UGEE_STATUS_OK) {
        ugee_engine_destroy(engine);
        return 3;
    }
    if (ugee_engine_hardware_read(engine, 4u, 32u, &hardware_value) != UGEE_STATUS_OK) {
        ugee_engine_destroy(engine);
        return 4;
    }
    if (hardware_value != UINT64_C(0x1004)) {
        ugee_engine_destroy(engine);
        return 5;
    }
    if (ugee_engine_hardware_write(engine, 0u, 32u, UINT64_C(0xCAFE)) != UGEE_STATUS_OK) {
        ugee_engine_destroy(engine);
        return 6;
    }

    ugee_engine_destroy(engine);
    return mock_register == UINT64_C(0xCAFE) ? 0 : 7;
}
