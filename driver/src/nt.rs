//! The parts of Windows' kernel interface that the filter uses. tests/layout.rs checks every size and place here against
//! layout.txt, which layout.c prints from Microsoft's headers.
#![allow(non_snake_case, non_camel_case_types, dead_code)]
use core::ffi::c_void;

pub type NTSTATUS = i32;
pub type Ptr = *mut c_void;

pub const SUCCESS: NTSTATUS = 0;
pub const ACCESS_DENIED: NTSTATUS = 0xC000_0022u32 as i32;
pub const INVALID_PARAMETER: NTSTATUS = 0xC000_000Du32 as i32;
pub const NO_RESOURCES: NTSTATUS = 0xC000_009Au32 as i32;
pub const NOT_SUPPORTED: NTSTATUS = 0xC000_00BBu32 as i32;
pub const CALLOUT_NOT_FOUND: NTSTATUS = 0xC022_0001u32 as i32; // STATUS_FWP_CALLOUT_NOT_FOUND

pub const FLT_REGISTRATION_VERSION: u16 = 515;
pub const IRP_MJ_CREATE: u8 = 0;
pub const IRP_MJ_SET_INFORMATION: u8 = 6;
pub const IRP_MJ_NETWORK_QUERY_OPEN: u8 = 242;
pub const IRP_MJ_OPERATION_END: u8 = 128;
pub const FLT_PREOP_SUCCESS_NO_CALLBACK: i32 = 1;
pub const FLT_PREOP_DISALLOW_FASTIO: i32 = 3;
pub const FLT_PREOP_COMPLETE: i32 = 4;
pub const NORMALIZED: u32 = 1 | 256; // FLT_FILE_NAME_NORMALIZED | FLT_FILE_NAME_QUERY_DEFAULT
pub const OPENED: u32 = 2 | 256;
pub const FLT_PORT_ALL_ACCESS: u32 = 2031617;
pub const SL_FORCE_ACCESS_CHECK: u8 = 1;
pub const FILE_OPEN_BY_FILE_ID: u32 = 8192;
pub const FILE_DELETE_ON_CLOSE: u32 = 4096;
pub const POOL_FLAG_PAGED: u64 = 256;
pub const POOL_FLAG_NON_PAGED: u64 = 64;
pub const OBJ_KERNEL_HANDLE: u32 = 512;
pub const OBJ_CASE_INSENSITIVE: u32 = 64;

// the network
pub const FILE_DEVICE_NETWORK: u32 = 18;
pub const FILE_DEVICE_SECURE_OPEN: u32 = 256;
pub const FWPS_METADATA_FIELD_PROCESS_ID: u32 = 32;
pub const FWPS_RIGHT_ACTION_WRITE: u32 = 1;
pub const FWP_ACTION_BLOCK: u32 = 4097;
pub const FWP_ACTION_PERMIT: u32 = 4098;
pub const FWP_ACTION_CONTINUE: u32 = 8198;
pub const FWP_CONDITION_FLAG_IS_LOOPBACK: u32 = 1;
pub const FWP_CONDITION_FLAG_IS_REAUTHORIZE: u32 = 4;
pub const FWP_UINT32: u32 = 3;
pub const FWP_BYTE_ARRAY16_TYPE: u32 = 11;
pub const FWP_BYTE_BLOB_TYPE: u32 = 12;
// FWPS_LAYER_ALE_AUTH_...
pub const CONNECT_V4: u16 = 48;
pub const CONNECT_V6: u16 = 50;
pub const ACCEPT_V4: u16 = 44;
pub const ACCEPT_V6: u16 = 46;

// the registry (REG_NOTIFY_CLASS)
#[allow(non_upper_case_globals)]
mod classes {
    pub const RegNtEnumerateKey: u32 = 5;
    pub const RegNtEnumerateValueKey: u32 = 6;
    pub const RegNtQueryKey: u32 = 7;
    pub const RegNtQueryValueKey: u32 = 8;
    pub const RegNtQueryMultipleValueKey: u32 = 9;
    pub const RegNtPreCreateKeyEx: u32 = 26;
    pub const RegNtPreOpenKeyEx: u32 = 28;
}
pub use classes::*;

/// Only its start: what the filter reads. The same for opening and creating a key.
#[repr(C)]
pub struct REG_OPEN_KEY_INFORMATION {
    pub CompleteName: *const UNICODE_STRING,
    pub RootObject: Ptr,
}
/// Only its start. All questions about an open key begin with the key.
#[repr(C)]
pub struct REG_QUERY_VALUE_KEY_INFORMATION {
    pub Object: Ptr,
    pub ValueName: *const UNICODE_STRING,
}

#[repr(C)]
pub struct GUID {
    pub Data1: u32,
    pub Data2: u16,
    pub Data3: u16,
    pub Data4: [u8; 8],
}

#[repr(C)]
pub struct FWPS_CALLOUT1 {
    pub calloutKey: GUID,
    pub flags: u32,
    pub classifyFn: unsafe extern "system" fn(*const FWPS_INCOMING_VALUES0, *const FWPS_INCOMING_METADATA_VALUES0, Ptr, *const u8, *const u8, u64, *mut FWPS_CLASSIFY_OUT0),
    pub notifyFn: unsafe extern "system" fn(u32, *const GUID, Ptr) -> NTSTATUS,
    pub flowDeleteFn: Ptr,
}

#[repr(C)]
pub struct FWPS_INCOMING_VALUES0 {
    pub layerId: u16,
    pub valueCount: u32,
    pub incomingValue: *const FWPS_INCOMING_VALUE0,
}
#[repr(C)]
pub struct FWPS_INCOMING_VALUE0 {
    pub kind: u32,  // FWP_VALUE0.type
    pub value: u64, // the value itself, or where it is
}
#[repr(C)]
pub struct FWP_BYTE_BLOB {
    pub size: u32,
    pub data: *const u8,
}
/// Only its start: what the filter reads.
#[repr(C)]
pub struct FWPS_INCOMING_METADATA_VALUES0 {
    pub currentMetadataValues: u32,
    pub Others: [u64; 7],
    pub processId: u64,
}
#[repr(C)]
pub struct FWPS_CLASSIFY_OUT0 {
    pub actionType: u32,
    pub outContext: u64,
    pub filterId: u64,
    pub rights: u32,
    pub flags: u32,
    pub reserved: u32,
}

#[repr(C)]
pub struct UNICODE_STRING {
    pub Length: u16, // bytes
    pub MaximumLength: u16,
    pub Buffer: *const u16,
}

#[repr(C)]
pub struct OBJECT_ATTRIBUTES {
    pub Length: u32,
    pub RootDirectory: Ptr,
    pub ObjectName: *const UNICODE_STRING,
    pub Attributes: u32,
    pub SecurityDescriptor: Ptr,
    pub SecurityQualityOfService: Ptr,
}

pub type PreOp = unsafe extern "system" fn(*mut FLT_CALLBACK_DATA, Ptr, *mut Ptr) -> i32;

#[repr(C)]
pub struct FLT_OPERATION_REGISTRATION {
    pub MajorFunction: u8,
    pub Flags: u32,
    pub PreOperation: Option<PreOp>,
    pub PostOperation: Ptr,
    pub Reserved1: Ptr,
}

#[repr(C)]
pub struct FLT_REGISTRATION {
    pub Size: u16,
    pub Version: u16,
    pub Flags: u32,
    pub ContextRegistration: Ptr,
    pub OperationRegistration: *const FLT_OPERATION_REGISTRATION,
    pub FilterUnloadCallback: Option<unsafe extern "system" fn(u32) -> NTSTATUS>,
    pub InstanceSetupCallback: Ptr,
    pub Others: [Ptr; 9],
}

#[repr(C)]
pub struct FLT_CALLBACK_DATA {
    pub Flags: u32,
    pub Thread: Ptr,
    pub Iopb: *mut FLT_IO_PARAMETER_BLOCK,
    pub Status: NTSTATUS, // IoStatus
    pub Information: usize,
    pub TagData: Ptr,
    pub Queue: [Ptr; 4],
    pub RequestorMode: i8,
}

#[repr(C)]
pub struct FLT_IO_PARAMETER_BLOCK {
    pub IrpFlags: u32,
    pub MajorFunction: u8,
    pub MinorFunction: u8,
    pub OperationFlags: u8,
    pub Reserved: u8,
    pub TargetFileObject: Ptr,
    pub TargetInstance: Ptr,
    pub Parameters: Parameters,
}

#[repr(C)]
pub union Parameters {
    pub Create: Create,
    pub SetFile: SetFile,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Create {
    pub SecurityContext: *const IO_SECURITY_CONTEXT,
    pub Options: u32, // the highest byte: what to do when it exists or not
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SetFile {
    pub Length: u32,
    pub Gap: u32, // not set by Windows
    pub FileInformationClass: u32,
    pub ParentOfTarget: Ptr,
    pub Flags: usize,
    pub InfoBuffer: *const FILE_RENAME_INFORMATION,
}

#[repr(C)]
pub struct IO_SECURITY_CONTEXT {
    pub SecurityQos: Ptr,
    pub AccessState: Ptr,
    pub DesiredAccess: u32,
    pub FullCreateOptions: u32,
}

#[repr(C)]
pub struct FILE_RENAME_INFORMATION {
    pub Flags: u32,
    pub RootDirectory: Ptr,
    pub FileNameLength: u32,
    pub FileName: [u16; 1],
}

#[repr(C)]
pub struct FLT_FILE_NAME_INFORMATION {
    pub Size: u16,
    pub NamesParsed: u16,
    pub Format: u32,
    pub Name: UNICODE_STRING,
    pub Volume: UNICODE_STRING,
}

#[repr(C)]
pub struct PS_CREATE_NOTIFY_INFO {
    pub Size: usize,
    pub Flags: u32,
    pub ParentProcessId: usize,
    pub CreatingProcess: usize, // CreatingThreadId.UniqueProcess
    pub CreatingThread: usize,
    pub FileObject: Ptr,
    pub ImageFileName: *const UNICODE_STRING,
    pub CommandLine: *const UNICODE_STRING,
    pub CreationStatus: NTSTATUS,
}

pub type ProcessNotify = unsafe extern "system" fn(Ptr, usize, *mut PS_CREATE_NOTIFY_INFO);
pub type Connect = unsafe extern "system" fn(Ptr, Ptr, Ptr, u32, *mut Ptr) -> NTSTATUS;
pub type Disconnect = unsafe extern "system" fn(Ptr);
pub type Message = unsafe extern "system" fn(Ptr, *const u8, u32, *mut u8, u32, *mut u32) -> NTSTATUS;

extern "system" {
    pub fn FltRegisterFilter(driver: Ptr, reg: *const FLT_REGISTRATION, filter: *mut Ptr) -> NTSTATUS;
    pub fn FltUnregisterFilter(filter: Ptr);
    pub fn FltStartFiltering(filter: Ptr) -> NTSTATUS;
    pub fn FltGetFileNameInformation(data: *mut FLT_CALLBACK_DATA, options: u32, info: *mut *mut FLT_FILE_NAME_INFORMATION) -> NTSTATUS;
    pub fn FltGetFileNameInformationUnsafe(file: Ptr, instance: Ptr, options: u32, info: *mut *mut FLT_FILE_NAME_INFORMATION) -> NTSTATUS;
    pub fn FltGetDestinationFileNameInformation(instance: Ptr, file: Ptr, root: Ptr, name: *const u16, length: u32, options: u32, info: *mut *mut FLT_FILE_NAME_INFORMATION) -> NTSTATUS;
    pub fn FltReleaseFileNameInformation(info: *mut FLT_FILE_NAME_INFORMATION);
    pub fn FltGetRequestorProcessId(data: *const FLT_CALLBACK_DATA) -> u32;
    pub fn FltBuildDefaultSecurityDescriptor(sd: *mut Ptr, access: u32) -> NTSTATUS;
    pub fn FltFreeSecurityDescriptor(sd: Ptr);
    pub fn FltCreateCommunicationPort(filter: Ptr, port: *mut Ptr, attributes: *const OBJECT_ATTRIBUTES, cookie: Ptr, connect: Connect, disconnect: Disconnect, message: Message, max: i32) -> NTSTATUS;
    pub fn FltCloseCommunicationPort(port: Ptr);
    pub fn FltCloseClientPort(filter: Ptr, port: *mut Ptr);
    pub fn FltInitializePushLock(lock: *mut usize);
    // the headers turn the short names into these since Windows 8.1
    pub fn FltAcquirePushLockSharedEx(lock: *mut usize, flags: u32);
    pub fn FltAcquirePushLockExclusiveEx(lock: *mut usize, flags: u32);
    pub fn FltReleasePushLockEx(lock: *mut usize, flags: u32);
    pub fn PsSetCreateProcessNotifyRoutineEx(routine: ProcessNotify, remove: u8) -> NTSTATUS;
    pub fn RtlPrefixUnicodeString(start: *const UNICODE_STRING, text: *const UNICODE_STRING, any_case: u8) -> u8;
    pub fn ExAllocatePool2(flags: u64, size: usize, tag: u32) -> Ptr;
    pub fn ExFreePoolWithTag(p: Ptr, tag: u32);
    pub fn KeQuerySystemTimePrecise(time: *mut i64);
    pub fn IoCreateDevice(driver: Ptr, more: u32, name: *const UNICODE_STRING, kind: u32, flags: u32, exclusive: u8, device: *mut Ptr) -> NTSTATUS;
    pub fn IoDeleteDevice(device: Ptr);
    pub fn FwpsCalloutRegister1(device: Ptr, callout: *const FWPS_CALLOUT1, id: *mut u32) -> NTSTATUS;
    pub fn FwpsCalloutUnregisterById0(id: u32) -> NTSTATUS;
    pub fn PsGetCurrentProcessId() -> usize;
    pub fn KeDelayExecutionThread(mode: i8, alertable: u8, interval: *const i64) -> NTSTATUS;
    pub fn ExAcquireSpinLockShared(lock: *mut i32) -> u8;
    pub fn ExReleaseSpinLockShared(lock: *mut i32, level: u8);
    pub fn ExAcquireSpinLockExclusive(lock: *mut i32) -> u8;
    pub fn ExReleaseSpinLockExclusive(lock: *mut i32, level: u8);
    pub fn KeAcquireSpinLockRaiseToDpc(lock: *mut usize) -> u8;
    pub fn KeReleaseSpinLock(lock: *mut usize, level: u8);
    pub fn CmRegisterCallbackEx(ask: unsafe extern "system" fn(Ptr, usize, Ptr) -> NTSTATUS, altitude: *const UNICODE_STRING, driver: Ptr, context: Ptr, cookie: *mut i64, reserved: Ptr) -> NTSTATUS;
    pub fn CmUnRegisterCallback(cookie: i64) -> NTSTATUS;
    pub fn CmCallbackGetKeyObjectIDEx(cookie: *const i64, object: Ptr, id: *mut usize, name: *mut *const UNICODE_STRING, flags: u32) -> NTSTATUS;
    pub fn CmCallbackReleaseKeyObjectIDEx(name: *const UNICODE_STRING);
    pub fn ExGetPreviousMode() -> i8;
    pub fn KeBugCheckEx(code: u32, a: usize, b: usize, c: usize, d: usize) -> !;
    /// copy.c: copies between the kernel and a program's memory; a bad address is an error, not a crash.
    pub fn pcb_copy(to: *mut u8, from: *const u8, size: usize, from_program: i32) -> NTSTATUS;
}

/// 0: the program itself, where waiting is allowed. Not a call in Windows either, only this register.
pub unsafe fn KeGetCurrentIrql() -> u64 {
    let level: u64;
    core::arch::asm!("mov {}, cr8", out(reg) level, options(nomem, nostack, preserves_flags));
    level
}
