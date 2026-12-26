#ifndef UGEE_UGEE_HPP
#define UGEE_UGEE_HPP

#include "ugee.h"

#include <array>
#include <cstddef>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace ugee {

class Error : public std::runtime_error {
public:
    Error(UgeeStatus status, const std::string& message)
        : std::runtime_error(message), status_(status) {}

    UgeeStatus status() const noexcept { return status_; }

private:
    UgeeStatus status_;
};

namespace detail {

template <typename ErrorCall>
std::string last_error(ErrorCall&& error_call) {
    std::size_t required = 0;
    UgeeStatus status = error_call(nullptr, 0, &required);
    if (status != UGEE_STATUS_BUFFER_TOO_SMALL && status != UGEE_STATUS_OK) {
        return "UGEE: não foi possível recuperar a mensagem de erro";
    }
    std::vector<char> buffer(required ? required : 1, '\0');
    status = error_call(buffer.data(), buffer.size(), &required);
    if (status != UGEE_STATUS_OK) {
        return "UGEE: não foi possível recuperar a mensagem de erro";
    }
    return std::string(buffer.data(), required);
}

template <typename ErrorCall>
[[noreturn]] void throw_status(UgeeStatus status, ErrorCall&& error_call) {
    std::string message = last_error(std::forward<ErrorCall>(error_call));
    if (message.empty()) {
        message = "operação UGEE falhou com status " + std::to_string(status);
    }
    throw Error(status, message);
}

template <typename Call, typename ErrorCall>
std::string fetch_json(Call&& call, ErrorCall&& error_call) {
    std::size_t required = 0;
    UgeeStatus status = call(nullptr, 0, &required);
    if (status != UGEE_STATUS_BUFFER_TOO_SMALL && status != UGEE_STATUS_OK) {
        throw_status(status, std::forward<ErrorCall>(error_call));
    }
    std::vector<char> buffer(required ? required : 1);
    status = call(buffer.data(), buffer.size(), &required);
    if (status != UGEE_STATUS_OK) {
        throw_status(status, std::forward<ErrorCall>(error_call));
    }
    return std::string(buffer.data(), required);
}

} // namespace detail

class Engine final {
public:
    explicit Engine(std::uint64_t max_input_bytes = UGEE_DEFAULT_MAX_INPUT_BYTES) {
        UgeeEngineOptions options{};
        options.struct_size = static_cast<std::uint32_t>(sizeof(options));
        options.abi_version = UGEE_ABI_VERSION;
        options.max_input_bytes = max_input_bytes;
        UgeeStatus status = ugee_engine_create(&options, &handle_);
        if (status != UGEE_STATUS_OK) {
            throw Error(status, "não foi possível criar o engine UGEE");
        }
    }

    ~Engine() { reset(); }

    Engine(const Engine&) = delete;
    Engine& operator=(const Engine&) = delete;

    Engine(Engine&& other) noexcept : handle_(std::exchange(other.handle_, nullptr)) {}

    Engine& operator=(Engine&& other) noexcept {
        if (this != &other) {
            reset();
            handle_ = std::exchange(other.handle_, nullptr);
        }
        return *this;
    }

    std::string inspectFile(const std::string& path_utf8) const {
        return detail::fetch_json(
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_inspect_file(handle_, path_utf8.c_str(), out, capacity, required);
            },
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_last_error(handle_, out, capacity, required);
            });
    }

    std::string inspectBytes(const std::string& file_name_utf8, const std::vector<std::uint8_t>& data) const {
        return detail::fetch_json(
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_inspect_bytes(
                    handle_, file_name_utf8.c_str(), data.data(), data.size(), out, capacity, required);
            },
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_last_error(handle_, out, capacity, required);
            });
    }

    std::string analyzeBytes(
        const std::string& file_name_utf8,
        const std::vector<std::uint8_t>& data,
        std::uint32_t target) const {
        return detail::fetch_json(
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_analyze_bytes(
                    handle_, file_name_utf8.c_str(), data.data(), data.size(), target,
                    out, capacity, required);
            },
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_last_error(handle_, out, capacity, required);
            });
    }

    std::string analyzeFile(const std::string& path_utf8, std::uint32_t target) const {
        return detail::fetch_json(
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_analyze_file(handle_, path_utf8.c_str(), target, out, capacity, required);
            },
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_last_error(handle_, out, capacity, required);
            });
    }

    std::string recompileFile(
        const std::string& source_utf8,
        const std::string& output_directory_utf8,
        std::uint32_t target,
        std::uint32_t host_abi = UGEE_HOST_ABI_AUTO) const {
        return detail::fetch_json(
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_recompile_file(
                    handle_, source_utf8.c_str(), output_directory_utf8.c_str(),
                    target, host_abi, out, capacity, required);
            },
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_last_error(handle_, out, capacity, required);
            });
    }

    std::string prepareLaunch(
        const std::string& launch_plan_json,
        const std::string& runtime_bindings_json = "{}") const {
        return detail::fetch_json(
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_prepare_launch(
                    handle_, launch_plan_json.c_str(), runtime_bindings_json.c_str(),
                    out, capacity, required);
            },
            [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_last_error(handle_, out, capacity, required);
            });
    }

    void setHardwareCallbacks(const UgeeHardwareCallbacks& callbacks) const {
        const UgeeStatus status = ugee_engine_set_hardware_callbacks(handle_, &callbacks);
        if (status != UGEE_STATUS_OK) {
            detail::throw_status(status, [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_engine_last_error(handle_, out, capacity, required);
            });
        }
    }

    UgeeEngine* nativeHandle() const noexcept { return handle_; }

private:
    UgeeEngine* handle_ = nullptr;

    void reset() noexcept {
        if (handle_) {
            ugee_engine_destroy(handle_);
            handle_ = nullptr;
        }
    }
};

class NativeProgram final {
public:
    explicit NativeProgram(const std::string& package_directory_utf8) {
        const UgeeStatus status = ugee_program_load(package_directory_utf8.c_str(), &handle_);
        if (status != UGEE_STATUS_OK) {
            throw Error(status, "não foi possível carregar o pacote nativo UGEE");
        }
    }

    ~NativeProgram() { reset(); }

    NativeProgram(const NativeProgram&) = delete;
    NativeProgram& operator=(const NativeProgram&) = delete;

    NativeProgram(NativeProgram&& other) noexcept : handle_(std::exchange(other.handle_, nullptr)) {}

    NativeProgram& operator=(NativeProgram&& other) noexcept {
        if (this != &other) {
            reset();
            handle_ = std::exchange(other.handle_, nullptr);
        }
        return *this;
    }

    void setHardwareCallbacks(const UgeeHardwareCallbacks& callbacks) const {
        const UgeeStatus status = ugee_program_set_hardware_callbacks(handle_, &callbacks);
        if (status != UGEE_STATUS_OK) {
            detail::throw_status(status, [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_program_last_error(handle_, out, capacity, required);
            });
        }
    }

    UgeeDispatchResult dispatch(
        std::array<std::uint64_t, UGEE_GUEST_REGISTER_COUNT>& registers,
        std::uint64_t start_pc,
        std::uint64_t max_blocks = 1) const {
        UgeeDispatchResult result{};
        result.struct_size = static_cast<std::uint32_t>(sizeof(result));
        result.abi_version = UGEE_ABI_VERSION;
        const UgeeStatus status = ugee_program_dispatch(
            handle_, registers.data(), registers.size(), start_pc, max_blocks, &result);
        if (status != UGEE_STATUS_OK) {
            detail::throw_status(status, [&](char* out, std::size_t capacity, std::size_t* required) {
                return ugee_program_last_error(handle_, out, capacity, required);
            });
        }
        return result;
    }

    UgeeProgram* nativeHandle() const noexcept { return handle_; }

private:
    UgeeProgram* handle_ = nullptr;

    void reset() noexcept {
        if (handle_) {
            ugee_program_destroy(handle_);
            handle_ = nullptr;
        }
    }
};

inline UgeeAbiInfo abiInfo() {
    UgeeAbiInfo info{};
    info.struct_size = static_cast<std::uint32_t>(sizeof(info));
    const UgeeStatus status = ugee_get_abi_info(&info);
    if (status != UGEE_STATUS_OK) {
        throw Error(status, "não foi possível consultar a ABI do UGEE");
    }
    return info;
}

} // namespace ugee

#endif // UGEE_UGEE_HPP
