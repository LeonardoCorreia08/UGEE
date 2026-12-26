#include "ugee/ugee.hpp"

#include <array>
#include <cstdint>
#include <string>
#include <type_traits>

static_assert(std::is_standard_layout<UgeeEngineOptions>::value, "C ABI options layout must stay standard");
static_assert(std::is_standard_layout<UgeeHardwareCallbacks>::value, "hardware callback layout must stay standard");
static_assert(UGEE_GUEST_REGISTER_COUNT == 40u, "guest register ABI changed");
static_assert(!std::is_copy_constructible<ugee::Engine>::value, "Engine must have unique ownership");
static_assert(std::is_move_constructible<ugee::Engine>::value, "Engine must be movable");
static_assert(!std::is_copy_constructible<ugee::NativeProgram>::value, "NativeProgram must have unique ownership");
static_assert(std::is_move_constructible<ugee::NativeProgram>::value, "NativeProgram must be movable");
#if UINTPTR_MAX == UINT64_MAX
static_assert(sizeof(UgeeEngineOptions) == 24u, "UgeeEngineOptions ABI layout changed");
static_assert(sizeof(UgeeAbiInfo) == 40u, "UgeeAbiInfo ABI layout changed");
static_assert(sizeof(UgeeHardwareCallbacks) == 32u, "UgeeHardwareCallbacks ABI layout changed");
static_assert(sizeof(UgeeDispatchResult) == 296u, "UgeeDispatchResult ABI layout changed");
#endif

int main() {
    ugee::Engine engine;
    const UgeeAbiInfo abi = ugee::abiInfo();
    if (abi.abi_version != UGEE_ABI_VERSION) {
        return 1;
    }

    std::array<std::uint64_t, UGEE_GUEST_REGISTER_COUNT> registers{};
    (void)registers;
    (void)engine.nativeHandle();
    return 0;
}
