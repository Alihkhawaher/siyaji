// The one part in C: Rust can't catch a bad address in the kernel.
#include <ntddk.h>

NTSTATUS pcb_copy(void *to, const void *from, SIZE_T size, int from_program) {
    if (!size) return STATUS_SUCCESS;
    __try {
        if (from_program) ProbeForRead((volatile void *)from, size, 1);
        else ProbeForWrite(to, size, 1);
        RtlCopyMemory(to, from, size);
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        return GetExceptionCode();
    }
    return STATUS_SUCCESS;
}
