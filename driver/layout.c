// Prints the sizes and places of everything src/nt.rs declares, from Microsoft's own headers. build.ps1 compares the two.
// Only the headers are used: nothing of the kernel is called, so it runs as a normal program.
#include <fltKernel.h>
#define NDIS_SUPPORT_NDIS6 1
#pragma warning(push)
#pragma warning(disable: 4201)
#include <ndis.h>
#include <fwpsk.h>
#pragma warning(pop)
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
    S(FWPS_CALLOUT1); O(FWPS_CALLOUT1, flags); O(FWPS_CALLOUT1, classifyFn); O(FWPS_CALLOUT1, notifyFn); O(FWPS_CALLOUT1, flowDeleteFn);
    O(FWPS_INCOMING_VALUES0, layerId); O(FWPS_INCOMING_VALUES0, valueCount); O(FWPS_INCOMING_VALUES0, incomingValue);
    S(FWPS_INCOMING_VALUE0); O(FWP_VALUE0, type); O(FWP_VALUE0, uint32); S(FWP_BYTE_BLOB); O(FWP_BYTE_BLOB, data);
    O(FWPS_INCOMING_METADATA_VALUES0, currentMetadataValues); O(FWPS_INCOMING_METADATA_VALUES0, processId);
    S(FWPS_CLASSIFY_OUT0); O(FWPS_CLASSIFY_OUT0, actionType); O(FWPS_CLASSIFY_OUT0, rights); O(FWPS_CLASSIFY_OUT0, flags);
    V(FWPS_METADATA_FIELD_PROCESS_ID); V(FWPS_RIGHT_ACTION_WRITE); V(FWP_ACTION_BLOCK); V(FWP_ACTION_PERMIT); V(FWP_ACTION_CONTINUE); V(FWP_CONDITION_FLAG_IS_LOOPBACK); V(FWP_CONDITION_FLAG_IS_REAUTHORIZE); printf("CALLOUT_NOT_FOUND %d\n", (int)STATUS_FWP_CALLOUT_NOT_FOUND);
    V(FWP_UINT8); V(FWP_UINT16); V(FWP_UINT32); V(FWP_BYTE_ARRAY16_TYPE); V(FWP_BYTE_BLOB_TYPE);
    V(FWPS_LAYER_ALE_AUTH_CONNECT_V4); V(FWPS_LAYER_ALE_AUTH_CONNECT_V6); V(FWPS_LAYER_ALE_AUTH_RECV_ACCEPT_V4); V(FWPS_LAYER_ALE_AUTH_RECV_ACCEPT_V6);
#define F(l) V(FWPS_FIELD_##l##_ALE_APP_ID); V(FWPS_FIELD_##l##_IP_REMOTE_ADDRESS); V(FWPS_FIELD_##l##_IP_REMOTE_PORT); V(FWPS_FIELD_##l##_IP_PROTOCOL); V(FWPS_FIELD_##l##_FLAGS)
    F(ALE_AUTH_CONNECT_V4); F(ALE_AUTH_CONNECT_V6); F(ALE_AUTH_RECV_ACCEPT_V4); F(ALE_AUTH_RECV_ACCEPT_V6);
    V(FILE_DEVICE_NETWORK); V(FILE_DEVICE_SECURE_OPEN); V(POOL_FLAG_NON_PAGED); S(EX_SPIN_LOCK); S(KSPIN_LOCK); S(GUID);
    return 0;
}
