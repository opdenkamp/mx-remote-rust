// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The client handle: making one, running it, and asking it what it has found.

use std::ffi::c_char;
use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

use mx_remote::{Config, DeviceTreeEntry, DeviceUid, EventHandler, Remote};

use crate::abi::{
    fail, from_io, from_send, guard, mxr_bay_uid_t, mxr_result_t, mxr_uid_t, opt_str, put_str,
    req_str,
};
use crate::events::{mxr_callbacks_t, Bridge};

/// Bytes an IPv4 address needs when written as text, the terminator included.
pub const MXR_IP_STRING_LEN: usize = 16;

/// A running client. Opaque: everything about it is reached through the
/// functions below.
pub struct mxr_remote_t {
    pub(crate) remote: Remote,
}

/// How a client finds the network.
///
/// Zeroing the whole struct asks for the default: both endpoints a unit has,
/// the discovery group and the subnet broadcast address, on whichever
/// interface the host picks, which is the right answer on a machine with one
/// network and an arbitrary one on any other. A client always runs both.
#[repr(C)]
pub struct mxr_config_t {
    /// For tests and development only: replaces both endpoints with one on
    /// this address, so a test runs on a scratch group rather than a live
    /// network. A production client leaves it null.
    pub target_ip: *const c_char,
    /// For tests and development only: the port of the one endpoint
    /// `target_ip` opens, zero meaning 8812. Ignored without it.
    pub port: u16,
    /// Selects the interface by address, as text. Null lets the host choose.
    ///
    /// It decides both which interface frames leave by and which one they are
    /// accepted on. Getting it wrong on a multi-homed host fails one-sidedly:
    /// devices are still discovered, because their broadcasts arrive by any
    /// route, while every request this client sends leaves by the wrong
    /// interface and is never answered.
    pub local_ip: *const c_char,
    /// Selects the interface by name, taking precedence over `local_ip`.
    ///
    /// An interface with no address of its own - a tagged VLAN - can be named
    /// only this way, and only on Linux.
    pub interface: *const c_char,
    /// The name this client advertises to devices. Null means a default.
    pub name: *const c_char,
    /// This client's identifier, in the form `mxr_uid_to_string()` writes.
    ///
    /// Null loads it from `uid_path`, generating and storing one on first run.
    /// It must be stable across restarts, or every peer counts each run as a
    /// new client.
    ///
    /// `mxr_uid_to_string()`: crate::mxr_uid_to_string
    pub uid: *const c_char,
    /// Where the identifier is kept. Null means `.mxr-uid` in the user's home
    /// directory.
    pub uid_path: *const c_char,
    /// The TCP port units fetch an overlay sync's logo images from. Zero
    /// picks a free one when the first sync with images is sent.
    pub logo_port: u16,
    /// The serial number this client advertises, at most 15 bytes. Null means
    /// `P9SN00000000`. A unit takes every other serial starting `P9SN0000` as
    /// a default serial, which a `mesh_device` must not announce.
    pub serial: *const c_char,
    /// The firmware version this client advertises. Null means this library's
    /// version.
    pub version: *const c_char,
    /// Announce this client as a mesh device rather than a management
    /// application: mesh support instead of management, which is what a mesh
    /// takes as a member and can hand its controller role to. Units then take
    /// writes from it only while they follow it as their controller. Units
    /// count a mesh device without bays as a member only when `serial` is not
    /// a default one: `P9SN00000000`, or one that does not start `P9SN0000`.
    pub mesh_device: bool,
    /// Read the source hardware address of every hello into the `mac` of
    /// `mxr_device_info_t`, as a unit stores it. A UDP socket never sees that
    /// address, so this opens a packet socket taking a copy of every IPv4
    /// frame on every interface, which `mxr_remote_start()` fails without.
    /// Linux only, and it needs `CAP_NET_RAW`.
    pub capture_hello_mac: bool,
    /// Announce this client as a dedicated mesh controller, one without bays
    /// of its own such as a router: it sends a `CONTROLLER_STATE` hello after
    /// its hello to every unit, at most every 10 s, and at once when
    /// `mxr_set_controller_role()` or `mxr_set_controller_parts()` changes
    /// it.
    pub dedicated_controller: bool,
    /// Take overlay syncs as a unit does: the hello announces
    /// `MXR_FEATURE_OSD_SYNC`, for which a source sends this client a sync of
    /// its own. `mxr_request_osd_sync()` and `mxr_request_osd_settings()` ask
    /// for a sync and its settings, which arrive at `on_device_update` (read
    /// with `mxr_osd_sync()`) and `on_osd_sync_setting_received`.
    pub osd_sync: bool,
}

/// Reads an address argument, where null means "not set".
unsafe fn opt_ip(ptr: *const c_char, what: &str) -> Result<Option<Ipv4Addr>, mxr_result_t> {
    // SAFETY: the caller guarantees a NUL-terminated string or null.
    let text = match unsafe { opt_str(ptr) }? {
        Some(s) => s,
        None => return Ok(None),
    };
    match Ipv4Addr::from_str(text) {
        Ok(ip) => Ok(Some(ip)),
        Err(_) => Err(fail(
            mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
            &format!("{what} is not an IPv4 address: {text:?}"),
        )),
    }
}

/// Builds the core crate's configuration from the caller's.
///
/// # Safety
///
/// Every non-null pointer in `c` is a NUL-terminated string.
unsafe fn to_config(c: &mxr_config_t) -> Result<Config, mxr_result_t> {
    // SAFETY: the caller guarantees NUL-terminated strings or null.
    let (target_ip, local_ip) = unsafe {
        (
            opt_ip(c.target_ip, "target_ip")?,
            opt_ip(c.local_ip, "local_ip")?,
        )
    };
    // SAFETY: as above.
    let (interface, name, uid_text, uid_path, serial, version) = unsafe {
        (
            opt_str(c.interface)?,
            opt_str(c.name)?,
            opt_str(c.uid)?,
            opt_str(c.uid_path)?,
            opt_str(c.serial)?,
            opt_str(c.version)?,
        )
    };
    let uid = match uid_text {
        Some(text) => match DeviceUid::from_str(text) {
            Ok(uid) => Some(uid),
            Err(e) => return Err(fail(mxr_result_t::MXR_ERR_INVALID_ARGUMENT, &e.to_string())),
        },
        None => None,
    };

    // Config is non_exhaustive, so it is filled in rather than built: a field
    // added upstream keeps whatever default it is given there.
    let mut config = Config::default();
    config.target_ip = target_ip;
    // Zero is not a port a socket can be sent to, so it is how the caller says
    // nothing rather than a value to pass on.
    config.port = (c.port != 0).then_some(c.port);
    config.local_ip = local_ip;
    config.interface = interface.map(str::to_owned);
    config.name = name.map(str::to_owned);
    config.serial = serial.map(str::to_owned);
    config.version = version.map(str::to_owned);
    config.uid = uid;
    config.uid_path = uid_path.map(PathBuf::from);
    config.logo_port = (c.logo_port != 0).then_some(c.logo_port);
    config.mesh_device = c.mesh_device;
    config.capture_hello_mac = c.capture_hello_mac;
    config.dedicated_controller = c.dedicated_controller;
    config.osd_sync = c.osd_sync;
    Ok(config)
}

/// Creates a client, without opening a socket yet.
///
/// `config` may be null for the defaults. `callbacks` may be null, and so may
/// any member of it: an event with no function pointer is dropped. `userdata`
/// is passed back to every callback and is never examined.
///
/// Returns null on failure, with the reason in
/// `mxr_last_error()`. The client must be released with
/// `mxr_remote_free()`.
///
/// # Safety
///
/// `config` and `callbacks` are null or point at initialised structs that
/// outlive the call, and every string in them is NUL-terminated. `userdata`
/// must remain valid, and safe to use from the library's own threads, until
/// `mxr_remote_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_new(
    config: *const mxr_config_t,
    callbacks: *const mxr_callbacks_t,
    userdata: *mut c_void,
) -> *mut mxr_remote_t {
    guard(std::ptr::null_mut(), || {
        // SAFETY: the caller guarantees an initialised struct or null.
        let config = match unsafe { config.as_ref() } {
            // SAFETY: its string members carry the same guarantee.
            Some(c) => match unsafe { to_config(c) } {
                Ok(c) => c,
                Err(_) => return std::ptr::null_mut(),
            },
            None => Config::default(),
        };
        // SAFETY: the caller guarantees an initialised table or null, and
        // guarantees userdata outlives the client.
        let handler: Arc<dyn EventHandler> = match unsafe { callbacks.as_ref() } {
            Some(table) => Arc::new(Bridge::new(table, userdata)),
            None => Arc::new(()),
        };
        match Remote::new(config, handler) {
            Ok(remote) => Box::into_raw(Box::new(mxr_remote_t { remote })),
            Err(e) => {
                fail(mxr_result_t::MXR_ERR_IO, &e.to_string());
                std::ptr::null_mut()
            }
        }
    })
}

/// Opens the socket and starts the receive and timer threads.
///
/// # Safety
///
/// `remote` is null or a handle from `mxr_remote_new()` that has not been
/// freed.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_start(remote: *const mxr_remote_t) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| from_io(r.remote.start()))
}

/// Stops the threads and closes the socket. Idempotent.
///
/// A handle that has been closed can be freed but not restarted.
///
/// # Safety
///
/// `remote` is null or a handle from `mxr_remote_new()` that has not been
/// freed.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_close(remote: *const mxr_remote_t) {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        r.remote.close();
        mxr_result_t::MXR_OK
    });
}

/// Closes the client and releases it. Null is ignored.
///
/// This waits for the receive and timer threads to finish, so a callback
/// running when it is called returns before it does - which means calling it
/// from inside a callback would deadlock.
///
/// # Safety
///
/// `remote` is null or a handle from `mxr_remote_new()` that has not already
/// been freed, and no other thread is using it.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_free(remote: *mut mxr_remote_t) {
    guard((), || {
        if remote.is_null() {
            return;
        }
        // SAFETY: the caller guarantees a handle from mxr_remote_new that has
        // not been freed, so this reclaims the box that call leaked.
        drop(unsafe { Box::from_raw(remote) });
    });
}

/// Runs `body` on a handle, rejecting null and catching a panic.
///
/// It takes a reference rather than the raw pointer so that the one unsafe
/// step - deciding that the caller's pointer is a live handle - stays at the
/// entry point, where the caller's guarantee is written down.
pub(crate) fn with(
    remote: Option<&mxr_remote_t>,
    body: impl FnOnce(&mxr_remote_t) -> mxr_result_t,
) -> mxr_result_t {
    guard(mxr_result_t::MXR_ERR_PANIC, || match remote {
        Some(r) => body(r),
        None => fail(
            mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
            "the client handle is null",
        ),
    })
}

/// Copies a list into a caller's array and reports how long the list is.
///
/// The return value is the full length whether or not it fitted, so a caller
/// can size a buffer by calling once with `cap` zero. `out` may be null only
/// when `cap` is zero.
///
/// # Safety
///
/// `out` is null or points at `cap` writable elements.
unsafe fn copy_out<T: Copy, U: Copy + Into<T>>(items: &[U], out: *mut T, cap: usize) -> usize {
    if !out.is_null() {
        // SAFETY: the caller guarantees cap writable elements at out.
        let dst = unsafe { std::slice::from_raw_parts_mut(out, cap) };
        for (slot, item) in dst.iter_mut().zip(items) {
            *slot = (*item).into();
        }
    }
    items.len()
}

/// Writes this client's own identifier.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// [`mxr_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_uid(
    remote: *const mxr_remote_t,
    out: *mut mxr_uid_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "uid output pointer is null",
            );
        }
        // SAFETY: checked non-null just above.
        unsafe { *out = r.remote.uid().into() };
        mxr_result_t::MXR_OK
    })
}

/// Writes the name this client advertises.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at `cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_name(
    remote: *const mxr_remote_t,
    out: *mut c_char,
    cap: usize,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() || cap == 0 {
            return fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "name buffer is null or empty",
            );
        }
        // SAFETY: the caller guarantees cap writable bytes at out.
        put_str(
            unsafe { std::slice::from_raw_parts_mut(out, cap) },
            r.remote.name(),
        );
        mxr_result_t::MXR_OK
    })
}

/// Changes the name this client advertises, which was `mxr_config_t::name`
/// until then. A change is announced at once when running.
///
/// A hello carries the first 16 characters. Every name set is kept until this
/// client is freed.
///
/// # Safety
///
/// `remote` is null or a live handle, and `name` is null or a NUL-terminated
/// UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_set_name(
    remote: *const mxr_remote_t,
    name: *const c_char,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        // SAFETY: the caller guarantees a NUL-terminated string or null.
        let name = match unsafe { req_str(name) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        r.remote.set_name(name);
        mxr_result_t::MXR_OK
    })
}

/// Sets the mesh controller this client announces it follows: the zero uid
/// for none, and its own uid while it is the controller.
///
/// The hello then announces mesh membership while there is one, and the mesh
/// controller role while it is this client and
/// `mxr_remote_set_mesh_bays_mapped()` says it has bays. Only the announcement
/// changes:
/// membership reports, and the units that follow this client, are the
/// caller's to keep in step. A change is announced at once.
///
/// # Safety
///
/// `remote` is null or a live handle.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_set_mesh_controller(
    remote: *const mxr_remote_t,
    controller: mxr_uid_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        r.remote.set_mesh_controller(controller.into());
        mxr_result_t::MXR_OK
    })
}

/// Sets whether the caller has mesh bays mapped: the inputs and outputs of the
/// units in its mesh, which a controller keeps.
///
/// A unit announces the mesh controller role only while it is its own
/// controller and has bays mapped, so a freshly promoted controller with none
/// does not, and neither does this client until this is set. A change is
/// announced at once.
///
/// # Safety
///
/// `remote` is null or a live handle.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_set_mesh_bays_mapped(
    remote: *const mxr_remote_t,
    mapped: bool,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        r.remote.set_mesh_bays_mapped(mapped);
        mxr_result_t::MXR_OK
    })
}

/// Sets whether this client's own setup is completed, which its hello
/// announces as `MXR_FEATURE_SETUP_COMPLETED`, as a unit's does. A change is
/// announced at once.
///
/// It marks only this client. `mxr_set_mesh_setup_completed()` marks the
/// units that hear it.
///
/// # Safety
///
/// `remote` is null or a live handle.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_set_setup_completed(
    remote: *const mxr_remote_t,
    completed: bool,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        r.remote.set_setup_completed(completed);
        mxr_result_t::MXR_OK
    })
}

/// Writes the features this client announces in its hello as of now, as
/// `MXR_FEATURE_*` bits: what a peer lists it with.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// `uint32_t`.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_features(
    remote: *const mxr_remote_t,
    out: *mut u32,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "features output pointer is null",
            );
        }
        // SAFETY: checked non-null just above.
        unsafe { *out = r.remote.features().bits() };
        mxr_result_t::MXR_OK
    })
}

/// Writes the mesh controller this client announces it follows, zero for
/// none.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// [`mxr_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_mesh_controller(
    remote: *const mxr_remote_t,
    out: *mut mxr_uid_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "controller output pointer is null",
            );
        }
        // SAFETY: checked non-null just above.
        unsafe { *out = r.remote.mesh_controller().into() };
        mxr_result_t::MXR_OK
    })
}

/// Writes the address this client sends to.
///
/// Fails with `MXR_ERR_NOT_CONNECTED` before `mxr_remote_start()`. `ip` needs
/// [`MXR_IP_STRING_LEN`] bytes; either output may be null to skip it.
///
/// # Safety
///
/// `remote` is null or a live handle, `ip` is null or points at `cap` writable
/// bytes, and `port` is null or points at a writable `uint16_t`.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_target(
    remote: *const mxr_remote_t,
    ip: *mut c_char,
    cap: usize,
    port: *mut u16,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        let target = match r.remote.target() {
            Some(t) => t,
            None => {
                return fail(
                    mxr_result_t::MXR_ERR_NOT_CONNECTED,
                    "the client has no socket",
                )
            }
        };
        if !ip.is_null() {
            if cap < MXR_IP_STRING_LEN {
                return fail(
                    mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                    "address buffer is shorter than MXR_IP_STRING_LEN",
                );
            }
            // SAFETY: the caller guarantees cap writable bytes at ip.
            let dst = unsafe { std::slice::from_raw_parts_mut(ip, cap) };
            put_str(dst, &target.ip().to_string());
        }
        if !port.is_null() {
            // SAFETY: the caller guarantees a writable uint16_t at port.
            unsafe { *port = target.port() };
        }
        mxr_result_t::MXR_OK
    })
}

/// Writes how many frames from other senders have parsed since
/// `mxr_remote_start()`.
///
/// It separates a mesh with nothing on it from an interface nothing is on: a
/// client that has discovered no device but is counting frames is hearing
/// traffic it cannot get answers from, which on a multi-homed host is what a
/// wrong `mxr_config_t::local_ip` looks like. Frames this client sent are not
/// counted, because the host loops its own multicast back whichever interface
/// was selected.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// `uint64_t`.
#[no_mangle]
pub unsafe extern "C" fn mxr_frames_received(
    remote: *const mxr_remote_t,
    out: *mut u64,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "frame count output pointer is null",
            );
        }
        // SAFETY: checked non-null just above.
        unsafe { *out = r.remote.frames_received() };
        mxr_result_t::MXR_OK
    })
}

/// Writes every device heard from, in the order a unit lists them - the
/// `mxr_device_tree()` walk without this client - and returns how many there
/// are.
///
/// A device silent for three times the window that takes it offline is
/// forgotten, as a unit forgets one, and one heard after that is listed last.
///
/// Returns the full count even when it exceeds `cap`, so calling with `cap`
/// zero sizes the buffer. Returns zero on a null handle.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` is null or points at `cap`
/// writable [`mxr_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_devices(
    remote: *const mxr_remote_t,
    out: *mut mxr_uid_t,
    cap: usize,
) -> usize {
    guard(0, || {
        // SAFETY: the caller guarantees a live handle or null.
        let Some(r) = (unsafe { remote.as_ref() }) else {
            fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "the client handle is null",
            );
            return 0;
        };
        // SAFETY: the caller guarantees cap writable elements at out.
        unsafe { copy_out(&r.remote.devices(), out, cap) }
    })
}

/// One device's place in the tree a unit lists its registry as.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct mxr_device_tree_entry_t {
    /// The device, or this client itself.
    pub uid: mxr_uid_t,
    /// How deep it sits: zero at the root, one under a device whose topology
    /// report listed it, and so on.
    pub depth: u32,
}

impl From<DeviceTreeEntry> for mxr_device_tree_entry_t {
    fn from(e: DeviceTreeEntry) -> Self {
        Self {
            uid: e.uid.into(),
            depth: u32::try_from(e.depth).unwrap_or(u32::MAX),
        }
    }
}

/// Writes every device heard from and this client, as a unit keeps its
/// registry: a tree walked depth first, a parent before its children, each
/// with its depth. Returns how many there are.
///
/// This client heads the root, and each device joins the end of it when first
/// heard. A device another one's topology report lists moves to the end of
/// that one's children, unless it is below it already, and back to the end of
/// the root once a later report leaves it out. Only a report differing byte
/// for byte from that device's last reshapes the tree, and only for devices
/// registered by then; a device not registered is skipped. A device the sender
/// sits below, the sender itself included, stays where it is. A forgotten
/// device's children move to the end of its parent's.
///
/// Returns the full count even when it exceeds `cap`, so calling with `cap`
/// zero sizes the buffer. Returns zero on a null handle.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` is null or points at `cap`
/// writable [`mxr_device_tree_entry_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_device_tree(
    remote: *const mxr_remote_t,
    out: *mut mxr_device_tree_entry_t,
    cap: usize,
) -> usize {
    guard(0, || {
        // SAFETY: the caller guarantees a live handle or null.
        let Some(r) = (unsafe { remote.as_ref() }) else {
            fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "the client handle is null",
            );
            return 0;
        };
        // SAFETY: the caller guarantees cap writable elements at out.
        unsafe { copy_out(&r.remote.device_tree(), out, cap) }
    })
}

/// Finds a device by its serial number.
///
/// # Safety
///
/// `remote` is null or a live handle, `serial` is a NUL-terminated string, and
/// `out` points at a writable [`mxr_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_device_by_serial(
    remote: *const mxr_remote_t,
    serial: *const c_char,
    out: *mut mxr_uid_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        // SAFETY: the caller guarantees a NUL-terminated string.
        let serial = match unsafe { req_str(serial) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        // SAFETY: the caller guarantees a writable mxr_uid_t.
        unsafe { write_uid(r.remote.device_by_serial(serial), out, "serial", serial) }
    })
}

/// Finds a device by serial number, name or identifier, in that order.
///
/// # Safety
///
/// `remote` is null or a live handle, `name` is a NUL-terminated string, and
/// `out` points at a writable [`mxr_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_resolve_device(
    remote: *const mxr_remote_t,
    name: *const c_char,
    out: *mut mxr_uid_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        // SAFETY: the caller guarantees a NUL-terminated string.
        let name = match unsafe { req_str(name) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        // SAFETY: the caller guarantees a writable mxr_uid_t.
        unsafe { write_uid(r.remote.resolve_device(name), out, "device", name) }
    })
}

/// Writes a device lookup's answer, or reports that it found nothing.
///
/// # Safety
///
/// `out` points at a writable [`mxr_uid_t`].
unsafe fn write_uid(
    found: Option<mx_remote::DeviceUid>,
    out: *mut mxr_uid_t,
    what: &str,
    key: &str,
) -> mxr_result_t {
    if out.is_null() {
        return fail(
            mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
            "uid output pointer is null",
        );
    }
    match found {
        Some(uid) => {
            // SAFETY: checked non-null just above.
            unsafe { *out = uid.into() };
            mxr_result_t::MXR_OK
        }
        None => fail(
            mxr_result_t::MXR_ERR_NOT_FOUND,
            &format!("no device with {what} {key:?}"),
        ),
    }
}

/// Finds a bay on a device by the name the device gives its port.
///
/// # Safety
///
/// `remote` is null or a live handle, `port_name` is a NUL-terminated string,
/// and `out` points at a writable [`mxr_bay_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_by_name(
    remote: *const mxr_remote_t,
    device: mxr_uid_t,
    port_name: *const c_char,
    out: *mut mxr_bay_uid_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        // SAFETY: the caller guarantees a NUL-terminated string.
        let port_name = match unsafe { req_str(port_name) } {
            Ok(s) => s,
            Err(code) => return code,
        };
        let found = r.remote.bay_by_name(device.into(), port_name);
        // SAFETY: the caller guarantees a writable mxr_bay_uid_t.
        unsafe { write_bay(found, out, &format!("no bay named {port_name:?}")) }
    })
}

/// Finds the source bay advertising a multicast group.
///
/// `audio` picks which of the bay's two streams the address is matched
/// against.
///
/// # Safety
///
/// `remote` is null or a live handle, `ip` is a NUL-terminated string, and
/// `out` points at a writable [`mxr_bay_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_by_stream_ip(
    remote: *const mxr_remote_t,
    ip: *const c_char,
    audio: bool,
    out: *mut mxr_bay_uid_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        // SAFETY: the caller guarantees a NUL-terminated string or null.
        let ip = match unsafe { opt_ip(ip, "ip") } {
            Ok(Some(ip)) => ip,
            Ok(None) => {
                return fail(
                    mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                    "a required string argument was null",
                )
            }
            Err(code) => return code,
        };
        let found = r.remote.bay_by_stream_ip(ip, audio);
        // SAFETY: the caller guarantees a writable mxr_bay_uid_t.
        unsafe { write_bay(found, out, &format!("no bay streams to {ip}")) }
    })
}

/// Writes a bay lookup's answer, or reports that it found nothing.
///
/// # Safety
///
/// `out` points at a writable [`mxr_bay_uid_t`].
unsafe fn write_bay(
    found: Option<mx_remote::BayUid>,
    out: *mut mxr_bay_uid_t,
    message: &str,
) -> mxr_result_t {
    if out.is_null() {
        return fail(
            mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
            "bay output pointer is null",
        );
    }
    match found {
        Some(bay) => {
            // SAFETY: checked non-null just above.
            unsafe { *out = bay.into() };
            mxr_result_t::MXR_OK
        }
        None => fail(mxr_result_t::MXR_ERR_NOT_FOUND, message),
    }
}

/// Reopens the sockets on a different interface, selected by address.
///
/// `local_ip` may be null to let the host choose again.
///
/// # Safety
///
/// `remote` is null or a live handle, and `local_ip` is null or a
/// NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_update_config(
    remote: *const mxr_remote_t,
    local_ip: *const c_char,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        // SAFETY: the caller guarantees a NUL-terminated string or null.
        let ip = match unsafe { opt_ip(local_ip, "local_ip") } {
            Ok(ip) => ip,
            Err(code) => return code,
        };
        from_io(r.remote.update_config(ip))
    })
}

/// Replaces the interfaces, by name, this client only announces itself on,
/// announcing on them at once when running. `count` zero, with `names` null
/// or not, announces on none.
///
/// Each hello goes there to both endpoints a unit has, from a socket that is
/// never read; nothing arriving there is taken. The `CONTROLLER_STATE` hello
/// of a `dedicated_controller` does not, since a unit hearing it refuses
/// every other controller's promotion. The hello there leaves out
/// `MXR_FEATURE_MANAGER`, `MXR_FEATURE_MESH_MASTER` and
/// `MXR_FEATURE_OSD_SYNC`, which invite a unit to act on this client. Each
/// interface is followed at its current address and skipped while it has
/// none.
///
/// # Safety
///
/// `remote` is null or a live handle, and `names` is null or points at
/// `count` NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn mxr_remote_set_announce_interfaces(
    remote: *const mxr_remote_t,
    names: *const *const c_char,
    count: usize,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        let names: &[*const c_char] = match (names.is_null(), count) {
            (_, 0) => &[],
            (true, _) => {
                return fail(
                    mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                    "names is null with a count above zero",
                )
            }
            // SAFETY: the caller guarantees count pointers at names.
            (false, _) => unsafe { std::slice::from_raw_parts(names, count) },
        };
        let mut interfaces = Vec::with_capacity(names.len());
        for &name in names {
            // SAFETY: the caller guarantees NUL-terminated strings.
            match unsafe { req_str(name) } {
                Ok(name) => interfaces.push(name.to_owned()),
                Err(code) => return code,
            }
        }
        r.remote.set_announce_interfaces(interfaces);
        mxr_result_t::MXR_OK
    })
}

/// Asks every device on the network to announce itself.
///
/// # Safety
///
/// `remote` is null or a live handle.
#[no_mangle]
pub unsafe extern "C" fn mxr_discover(remote: *const mxr_remote_t) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| from_send(r.remote.discover()))
}
