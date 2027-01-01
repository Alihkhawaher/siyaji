// Prints the sizes and places of everything src/nt.rs declares, from Microsoft's own headers. build.ps1 compares the two.
// Only the headers are used: nothing of the kernel is called, so it runs as a normal program.
#include <fltKernel.h>
int __cdecl printf(const char *, ...);
#define S(t) printf("%s %d\n", #t, (int)sizeof(t))
#define O(t, f) printf("%s.%s %d\n", #t, #f, (int)FIELD_OFFSET(t, f))
#define V(x) printf("%s %lld\n", #x, (long long)(x))
int __cdecl main(void) {
    S(FLT_REGISTRATION); O(FLT_REGISTRATION, Version); O(FLT_REGISTRATION, Flags); O(FLT_REGISTRATION, ContextRegistration);
    O(FLT_REGISTRATION, OperationRegistration); O(FLT_REGISTRATION, FilterUnloadCallback); O(FLT_REGISTRATION, InstanceSetupCallback);
    S(FLT_OPERATION_REGISTRATION); O(FLT_OPERATION_REGISTRATION, Flags); O(FLT_OPERATION_REGISTRATION, PreOperation);
    O(FLT_OPERATION_REGISTRATION, PostOperation);
    O(FLT_CALLBACK_DATA, Flags); O(FLT_CALLBACK_DATA, Iopb); O(FLT_CALLBACK_DATA, IoStatus); O(FLT_CALLBACK_DATA, RequestorMode);
    O(FLT_IO_PARAMETER_BLOCK, MajorFunction); O(FLT_IO_PARAMETER_BLOCK, Parameters);
    O(FLT_IO_PARAMETER_BLOCK, Parameters.Create.SecurityContext); O(FLT_IO_PARAMETER_BLOCK, Parameters.Create.Options);
    O(IO_SECURITY_CONTEXT, DesiredAccess);
    O(FLT_FILE_NAME_INFORMATION, Name); O(FLT_FILE_NAME_INFORMATION, Volume);
    S(PS_CREATE_NOTIFY_INFO); O(PS_CREATE_NOTIFY_INFO, ParentProcessId); O(PS_CREATE_NOTIFY_INFO, CreatingThreadId);
    O(PS_CREATE_NOTIFY_INFO, FileObject); O(PS_CREATE_NOTIFY_INFO, CreationStatus);
    O(FLT_IO_PARAMETER_BLOCK, TargetFileObject); O(FLT_IO_PARAMETER_BLOCK, TargetInstance);
    O(FLT_IO_PARAMETER_BLOCK, Parameters.SetFileInformation.FileInformationClass); O(FLT_IO_PARAMETER_BLOCK, Parameters.SetFileInformation.InfoBuffer);
    O(FILE_RENAME_INFORMATION, RootDirectory); O(FILE_RENAME_INFORMATION, FileNameLength); O(FILE_RENAME_INFORMATION, FileName);
    S(OBJECT_ATTRIBUTES); O(OBJECT_ATTRIBUTES, ObjectName); O(OBJECT_ATTRIBUTES, Attributes); O(OBJECT_ATTRIBUTES, SecurityDescriptor);
    S(UNICODE_STRING); S(EX_PUSH_LOCK);
    V(FLT_REGISTRATION_VERSION); V(IRP_MJ_CREATE); V(IRP_MJ_NETWORK_QUERY_OPEN); V(IRP_MJ_OPERATION_END);
    V(FLT_PREOP_SUCCESS_NO_CALLBACK); V(FLT_PREOP_COMPLETE); V(FLT_PREOP_DISALLOW_FASTIO);
    V(FLT_FILE_NAME_NORMALIZED); V(FLT_FILE_NAME_OPENED); V(FLT_FILE_NAME_QUERY_DEFAULT); V(FLT_PORT_ALL_ACCESS);
    V(FILE_OPEN_BY_FILE_ID); V(FILE_DELETE_ON_CLOSE); V(IRP_MJ_SET_INFORMATION); V(FileRenameInformation); V(FileLinkInformation);
    V(FileRenameInformationEx); V(FileLinkInformationEx); V(POOL_FLAG_PAGED); V(OBJ_KERNEL_HANDLE); V(OBJ_CASE_INSENSITIVE); V(SL_OPEN_PAGING_FILE); V(SL_FORCE_ACCESS_CHECK);
    O(FLT_IO_PARAMETER_BLOCK, OperationFlags);
    return 0;
}
