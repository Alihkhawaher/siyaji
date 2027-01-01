//! Every size and place in src/nt.rs, against layout.txt from Microsoft's headers.
#[path = "../src/nt.rs"]
mod nt;
use nt::*;
use std::mem::{offset_of, size_of};

#[test]
fn the_same_as_microsofts_headers() {
    let t = include_str!("../layout.txt");
    let want = |k: &str| -> i64 { t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' ')?.parse().ok()).unwrap_or_else(|| panic!("{k} is not in layout.txt")) };
    let mut n = 0;
    let mut is = |k: &str, have: i64| {
        assert_eq!(have, want(k), "{k}");
        n += 1;
    };
    macro_rules! size { ($($t:ident),*) => { $(is(stringify!($t), size_of::<$t>() as i64);)* } }
    macro_rules! at { ($t:ident: $($f:ident),*) => { $(is(concat!(stringify!($t), ".", stringify!($f)), offset_of!($t, $f) as i64);)* } }
    macro_rules! value { ($($t:ident),*) => { $(is(stringify!($t), $t as i64);)* } }
    size!(FLT_REGISTRATION, FLT_OPERATION_REGISTRATION, PS_CREATE_NOTIFY_INFO, OBJECT_ATTRIBUTES, UNICODE_STRING);
    at!(FLT_REGISTRATION: Version, Flags, ContextRegistration, OperationRegistration, FilterUnloadCallback, InstanceSetupCallback);
    at!(FLT_OPERATION_REGISTRATION: Flags, PreOperation, PostOperation);
    at!(FLT_CALLBACK_DATA: Flags, Iopb, RequestorMode);
    at!(FLT_IO_PARAMETER_BLOCK: MajorFunction, OperationFlags, Parameters, TargetFileObject, TargetInstance);
    at!(IO_SECURITY_CONTEXT: DesiredAccess);
    at!(FLT_FILE_NAME_INFORMATION: Name, Volume);
    at!(PS_CREATE_NOTIFY_INFO: ParentProcessId, FileObject, CreationStatus);
    at!(FILE_RENAME_INFORMATION: RootDirectory, FileNameLength, FileName);
    at!(OBJECT_ATTRIBUTES: ObjectName, Attributes, SecurityDescriptor);
    value!(FLT_REGISTRATION_VERSION, IRP_MJ_CREATE, IRP_MJ_NETWORK_QUERY_OPEN, IRP_MJ_OPERATION_END, IRP_MJ_SET_INFORMATION);
    value!(FLT_PREOP_SUCCESS_NO_CALLBACK, FLT_PREOP_COMPLETE, FLT_PREOP_DISALLOW_FASTIO, FLT_PORT_ALL_ACCESS);
    value!(SL_FORCE_ACCESS_CHECK, FILE_OPEN_BY_FILE_ID, FILE_DELETE_ON_CLOSE, POOL_FLAG_PAGED, OBJ_KERNEL_HANDLE, OBJ_CASE_INSENSITIVE);
    size!(FWPS_CALLOUT1, FWPS_INCOMING_VALUE0, FWP_BYTE_BLOB, FWPS_CLASSIFY_OUT0, GUID);
    at!(FWPS_CALLOUT1: flags, classifyFn, notifyFn, flowDeleteFn);
    at!(FWPS_INCOMING_VALUES0: layerId, valueCount, incomingValue);
    at!(FWPS_INCOMING_METADATA_VALUES0: currentMetadataValues, processId);
    at!(FWPS_CLASSIFY_OUT0: actionType, rights, flags);
    at!(FWP_BYTE_BLOB: data);
    value!(FILE_DEVICE_NETWORK, FILE_DEVICE_SECURE_OPEN, POOL_FLAG_NON_PAGED, FWPS_METADATA_FIELD_PROCESS_ID, FWPS_RIGHT_ACTION_WRITE);
    value!(FWP_ACTION_BLOCK, FWP_ACTION_PERMIT, FWP_ACTION_CONTINUE, FWP_CONDITION_FLAG_IS_LOOPBACK, FWP_BYTE_BLOB_TYPE);
    value!(FWP_CONDITION_FLAG_IS_REAUTHORIZE, FWP_UINT32, FWP_BYTE_ARRAY16_TYPE, CALLOUT_NOT_FOUND);
    is("FWP_VALUE0.type", offset_of!(FWPS_INCOMING_VALUE0, kind) as i64);
    is("FWP_VALUE0.uint32", offset_of!(FWPS_INCOMING_VALUE0, value) as i64);
    is("EX_SPIN_LOCK", size_of::<i32>() as i64);
    is("KSPIN_LOCK", size_of::<usize>() as i64);
    for (name, layer, flags) in [("CONNECT_V4", CONNECT_V4, 12), ("CONNECT_V6", CONNECT_V6, 12), ("RECV_ACCEPT_V4", ACCEPT_V4, 11), ("RECV_ACCEPT_V6", ACCEPT_V6, 11)] {
        is(&format!("FWPS_LAYER_ALE_AUTH_{name}"), layer as i64);
        // the places that classify() in src/net.rs reads
        for (field, at) in [("ALE_APP_ID", 0), ("IP_REMOTE_ADDRESS", 6), ("IP_REMOTE_PORT", 7), ("FLAGS", flags)] {
            is(&format!("FWPS_FIELD_ALE_AUTH_{name}_{field}"), at);
        }
    }
    value!(RegNtEnumerateKey, RegNtEnumerateValueKey, RegNtQueryKey, RegNtQueryValueKey, RegNtQueryMultipleValueKey, RegNtPreCreateKeyEx, RegNtPreOpenKeyEx);
    at!(REG_OPEN_KEY_INFORMATION: CompleteName, RootObject);
    at!(REG_QUERY_VALUE_KEY_INFORMATION: Object, ValueName);
    // registry() in src/facts.rs reads the key from the start of each of these
    for s in ["REG_ENUMERATE_KEY_INFORMATION", "REG_ENUMERATE_VALUE_KEY_INFORMATION", "REG_QUERY_KEY_INFORMATION", "REG_QUERY_MULTIPLE_VALUE_KEY_INFORMATION"] {
        is(&format!("{s}.Object"), 0);
    }
    is("LARGE_INTEGER", size_of::<i64>() as i64);
    is("KPROCESSOR_MODE", size_of::<i8>() as i64);
    let p = offset_of!(FLT_IO_PARAMETER_BLOCK, Parameters);
    is("FLT_CALLBACK_DATA.IoStatus", offset_of!(FLT_CALLBACK_DATA, Status) as i64);
    is("PS_CREATE_NOTIFY_INFO.CreatingThreadId", offset_of!(PS_CREATE_NOTIFY_INFO, CreatingProcess) as i64);
    is("FLT_IO_PARAMETER_BLOCK.Parameters.Create.SecurityContext", (p + offset_of!(Create, SecurityContext)) as i64);
    is("FLT_IO_PARAMETER_BLOCK.Parameters.Create.Options", (p + offset_of!(Create, Options)) as i64);
    is("FLT_IO_PARAMETER_BLOCK.Parameters.SetFileInformation.FileInformationClass", (p + offset_of!(SetFile, FileInformationClass)) as i64);
    is("FLT_IO_PARAMETER_BLOCK.Parameters.SetFileInformation.InfoBuffer", (p + offset_of!(SetFile, InfoBuffer)) as i64);
    is("EX_PUSH_LOCK", size_of::<usize>() as i64);
    assert_eq!(NORMALIZED as i64, want("FLT_FILE_NAME_NORMALIZED") | want("FLT_FILE_NAME_QUERY_DEFAULT"));
    assert_eq!(OPENED as i64, want("FLT_FILE_NAME_OPENED") | want("FLT_FILE_NAME_QUERY_DEFAULT"));
    assert_eq!([10, 11, 65, 72], ["FileRenameInformation", "FileLinkInformation", "FileRenameInformationEx", "FileLinkInformationEx"].map(want));
    println!("{n} compared");
}
