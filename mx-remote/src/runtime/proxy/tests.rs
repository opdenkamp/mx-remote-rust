// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The link to a driver proxy, against the contract's test vectors where
//! they reach, and against frames sealed the same way where they do not.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use super::crypto::tests::{hex, key, nc, nd, pc, secret, UC, UD};
use super::crypto::{seal, session_key};
use super::link::{Link, Out, JOIN_TIMEOUT};
use super::{ProxyConfig, ProxyJoinStatus, ProxyPairStatus, ProxyResult};
use crate::raw::FrameHeader;
use crate::wire::{DeviceUid, SendError};

const AT: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 20);
const MOVED: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 21);
const MESH: DeviceUid = DeviceUid::from_array([0xC1; 16]);

/// The contract's frames, whole datagrams.
const JOIN: &str =
    "50383600d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0590012000102101112131415161718191a1b1c1d1e1f";
const CHALLENGE: &str = "50383600c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c05900210002101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f";
const PROOF: &str = "50383600d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d05900410003101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2fc741ea4219e28b61acf6d769170f85e4bbb917cc6037e4b143cacfdb79498964";
const RESULT_0: &str = "50383600c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0590044000400003c101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f5cc199dda79a3c1fe4f4035d99fb0750a80af5ff0c23b0700e562c1838d62c96";
const INFO_SEALED: &str = "50383600c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c059004300060000000000000001ee171a7131fa91deab463785cf56520cdf24ead97a627562a2ee17a44e23e794a5e4bc81e2d8e803e47a73faa8fcebee40934e268401b35af8ff";
const HELLO_SEALED: &str = "50383600d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0590067000600000000000000016aa101b4db47405bf52fb011548644769dacb26a56a082128daf9fdcad7931139f56a11e13f1afc877952d9d0c310bd9d6db2f5709a196abb9f89a63dde8902d892336b6088618b33e4e51a1504efba4591d070f75ae3b1b9aa14c45bf17";
const PAIR_REQUEST: &str = "50383600d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0590055000802675dd574ed7789310b3d2e7681f3790b466c773b1521fecf36577958371ea52f0e486f6d6520417373697374616e740e686173732d6d782d72656d6f74650631352e302e300d686f6d65617373697374616e74";
const APPROVED: &str = "50383600c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c059004200090079a631eede1bf9c98f12032cdeadd0e7a079398fc786b88cc846ec89af85a51ac276527dbfc9b4a6056d0fee05861570ee813946b50bc1826ab97c9e47ea0292";
const ANNOUNCE: &str = "50383600c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c059002200000279a631eede1bf9c98f12032cdeadd0e7a079398fc786b88cc846ec89af85a51a";
/// The driver's hello the contract seals as its first `DATA`.
const DRIVER_HELLO: &str = "50380100d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d00000360000000000486f6d6520417373697374616e74000000000000000000000000000000000000000000000000000000000000000000000000";
/// A hello, as the mesh relays one.
const HELLO: &str = "50380100d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0000036003600486f6d65204173736973742e00000000000000000000000000000000000000000000000000000000000000000000000000000800";

/// The configuration the fixtures were made for.
fn config(controller_key: Option<[u8; 32]>) -> ProxyConfig {
    let mut c = ProxyConfig::new(AT, UC, secret(), "Home Assistant");
    "hass-mx-remote".clone_into(&mut c.application);
    "15.0.0".clone_into(&mut c.version);
    "homeassistant".clone_into(&mut c.host);
    c.controller_key = controller_key;
    c
}

/// A link paired with the fixtures' controller key.
fn link() -> Link {
    config(Some(pc())).link(UD).expect("a link")
}

/// A link with no controller key pinned.
fn unpaired() -> Link {
    config(None).link(UD).expect("a link")
}

fn fixed() -> Option<[u8; 16]> {
    Some(nd())
}

/// A link joined with the fixed nonces, as of `now`.
fn joined(now: Instant) -> Link {
    let mut l = link();
    let _ = l.tick(now, fixed);
    let _ = l.receive(AT, &hex(CHALLENGE), now);
    let outs = l.receive(AT, &hex(RESULT_0), now);
    assert_eq!(
        outs,
        vec![Out::Status(ProxyJoinStatus::Joined {
            lease: Duration::from_secs(60)
        })]
    );
    l
}

/// Lets a link joined at `now` find that its controller reports no mesh
/// preset, so no later tick says so.
fn judge_preset(l: &mut Link, now: Instant) {
    let outs = l.tick(now + Duration::from_secs(5), fixed);
    assert!(matches!(outs[..], [Out::Preset(_)]), "{outs:?}");
}

/// A `PROXY` frame from `sender`.
fn proxy(sender: DeviceUid, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0; FrameHeader::LEN];
    FrameHeader {
        protocol: 0x36,
        sender,
        opcode: 0x59,
        payload_len: payload.len() as u16,
    }
    .write_into(&mut f);
    f.extend_from_slice(payload);
    f
}

/// `inner` sealed by the controller at `counter`, as `DATA`.
fn from_controller(counter: u64, inner: &[u8]) -> Vec<u8> {
    let c2d = session_key(&key(), &nd(), &nc(), UD, UC, b"c2d");
    let mut f = proxy(UC, &[0; 9]);
    f[22..24].copy_from_slice(&((9 + inner.len() + 16) as u16).to_le_bytes());
    f[24] = 6;
    f[25..33].copy_from_slice(&counter.to_be_bytes());
    let sealed = seal(&c2d, counter, &f, inner);
    f.extend_from_slice(&sealed);
    f
}

/// A hello from `sender`, as the mesh relays one.
fn hello_from(sender: DeviceUid) -> Vec<u8> {
    let mut f = hex(HELLO);
    f[4..20].copy_from_slice(sender.as_bytes());
    f
}

/// The join, step by step: `JOIN`, the `PROOF` answering the
/// `CHALLENGE`, and a `RESULT 0` taken with its proof.
#[test]
fn the_join_holds() {
    let now = Instant::now();
    let mut l = link();
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(JOIN))]);
    assert_eq!(
        l.receive(AT, &hex(CHALLENGE), now),
        vec![Out::Send(AT, hex(PROOF))]
    );
    assert!(!l.joined());
    let _ = l.receive(AT, &hex(RESULT_0), now);
    assert!(l.joined());
}

/// The contract's `INFO` opens, and names the controller on its mesh.
#[test]
fn the_info_opens() {
    let now = Instant::now();
    let mut l = joined(now);
    assert_eq!(l.receive(AT, &hex(INFO_SEALED), now), vec![]);
    assert_eq!(l.mesh_uid(), Some(MESH));
}

/// The driver's hello seals to the contract's first `DATA`.
#[test]
fn the_hello_seals() {
    let mut l = joined(Instant::now());
    assert_eq!(
        l.seal(&hex(DRIVER_HELLO)).ok(),
        Some((AT, hex(HELLO_SEALED)))
    );
}

/// A payload of 1420 bytes is sealed and one of 1421 refused, before it
/// takes a counter: the next frame still seals as the session's first.
#[test]
fn a_payload_the_controller_would_drop_is_refused() {
    let mut l = joined(Instant::now());
    let frame = |len: usize| {
        let mut f = vec![0; FrameHeader::LEN];
        FrameHeader {
            protocol: 0x36,
            sender: uid(7),
            opcode: 0x55,
            payload_len: len as u16,
        }
        .write_into(&mut f);
        f.resize(FrameHeader::LEN + len, 0xA5);
        f
    };
    assert!(matches!(
        l.seal(&frame(1421)),
        Err(SendError::PayloadTooLong {
            len: 1421,
            max: 1420
        })
    ));
    assert_eq!(
        l.seal(&hex(DRIVER_HELLO)).ok(),
        Some((AT, hex(HELLO_SEALED)))
    );
    assert!(l.seal(&frame(1420)).is_ok());
}

/// A frame the controller relays opens to itself, once.
#[test]
fn a_relayed_frame_is_taken_once() {
    let now = Instant::now();
    let mut l = joined(now);
    let frame = hello_from(uid(9));
    let data = from_controller(2, &frame);
    assert_eq!(l.receive(AT, &data, now), vec![Out::Frame(AT, frame)]);
    assert_eq!(l.receive(AT, &data, now), vec![], "a replay was taken");
}

fn uid(n: u8) -> DeviceUid {
    DeviceUid::from_array([n; 16])
}

/// Nothing is sent before a session is up.
#[test]
fn nothing_is_sealed_before_a_join() {
    let mut l = link();
    assert!(matches!(l.seal(&hex(HELLO)), Err(SendError::NotConnected)));
}

/// A challenge for another nonce, from another address or under another
/// uid is not answered.
#[test]
fn only_the_joins_own_challenge_is_answered() {
    let now = Instant::now();
    let mut wrong_nonce = hex(CHALLENGE);
    wrong_nonce[25] ^= 1;
    let mut wrong_uid = hex(CHALLENGE);
    wrong_uid[4] ^= 1;
    for (from, data) in [(AT, wrong_nonce), (MOVED, hex(CHALLENGE)), (AT, wrong_uid)] {
        let mut l = link();
        let _ = l.tick(now, fixed);
        assert_eq!(l.receive(from, &data, now), vec![], "{from}");
    }
}

/// A `RESULT 0` is taken only with the controller's proof for this join,
/// and only after its challenge.
#[test]
fn a_join_is_taken_only_with_the_controllers_proof() {
    let now = Instant::now();
    let mut early = link();
    let _ = early.tick(now, fixed);
    assert_eq!(
        early.receive(AT, &hex(RESULT_0), now),
        vec![],
        "before the challenge"
    );

    for at in [6, 22, 40, 67] {
        let mut forged = hex(RESULT_0);
        forged[FrameHeader::LEN + at] ^= 1;
        let mut l = link();
        let _ = l.tick(now, fixed);
        let _ = l.receive(AT, &hex(CHALLENGE), now);
        assert_eq!(l.receive(AT, &forged, now), vec![], "byte {at} changed");
        assert!(!l.joined());
    }
}

/// A join with no answer fails after 10 s, and the next join to that
/// address waits 10, 20, 40, then 60 s after each failure.
#[test]
fn an_unanswered_join_backs_off() {
    let start = Instant::now();
    let mut l = link();
    let mut at = start;
    let _ = l.tick(at, fixed);
    for wait in [10, 20, 40, 60, 60] {
        at += JOIN_TIMEOUT;
        let outs = l.tick(at, fixed);
        assert_eq!(outs, vec![Out::Status(ProxyJoinStatus::NoAnswer)]);
        let wait = Duration::from_secs(wait);
        assert_eq!(l.tick(at + wait - Duration::from_millis(1), fixed), vec![]);
        at += wait;
        assert_eq!(
            l.tick(at, fixed),
            vec![Out::Send(AT, hex(JOIN))],
            "after {wait:?}"
        );
    }
}

/// A refusal is reported, and backs off as no answer does.
#[test]
fn a_refused_join_is_reported_and_backs_off() {
    let now = Instant::now();
    let mut l = link();
    let _ = l.tick(now, fixed);
    let refusal = proxy(UC, &[4, 1, 0, 60]);
    assert_eq!(
        l.receive(AT, &refusal, now),
        vec![Out::Status(ProxyJoinStatus::Refused(
            ProxyResult::BAD_PROOF
        ))]
    );
    assert_eq!(l.tick(now + Duration::from_secs(9), fixed), vec![]);
    assert_eq!(
        l.tick(now + Duration::from_secs(10), fixed),
        vec![Out::Send(AT, hex(JOIN))]
    );
}

/// A session with nothing from the controller for its lease expires, and
/// the link joins again at once.
#[test]
fn a_silent_lease_expires_and_joins_again() {
    let now = Instant::now();
    let mut l = joined(now);
    judge_preset(&mut l, now);
    let _ = l.receive(AT, &hex(INFO_SEALED), now + Duration::from_secs(30));
    let lease_end = now + Duration::from_secs(90);
    assert_eq!(l.tick(lease_end - Duration::from_millis(1), fixed), vec![]);
    assert_eq!(
        l.tick(lease_end, fixed),
        vec![
            Out::Status(ProxyJoinStatus::LeaseExpired),
            Out::Send(AT, hex(JOIN))
        ]
    );
    assert!(!l.joined());
}

/// A frame that fails its check is dropped and renews nothing.
#[test]
fn a_tampered_frame_is_dropped() {
    let now = Instant::now();
    let mut l = joined(now);
    let mut data = from_controller(2, &hello_from(uid(9)));
    let last = data.len() - 1;
    data[last] ^= 1;
    assert_eq!(l.receive(AT, &data, now + Duration::from_secs(59)), vec![]);
    assert_eq!(
        l.tick(now + Duration::from_secs(60), fixed).first(),
        Some(&Out::Status(ProxyJoinStatus::LeaseExpired))
    );
}

/// `DATA` from anywhere but the session's address is not taken.
#[test]
fn data_from_elsewhere_is_not_taken() {
    let now = Instant::now();
    let mut l = joined(now);
    assert_eq!(
        l.receive(MOVED, &from_controller(2, &hello_from(uid(9))), now),
        vec![]
    );
}

/// The controller's `LEAVE` and a `NOT_JOINED` from it end the session.
#[test]
fn the_controller_ends_a_session() {
    let now = Instant::now();
    let mut l = joined(now);
    let leave = from_controller(2, &proxy(UC, &[5]));
    assert_eq!(
        l.receive(AT, &leave, now),
        vec![Out::Status(ProxyJoinStatus::Left)]
    );
    assert!(!l.joined());

    let mut l = joined(now);
    assert_eq!(
        l.receive(AT, &proxy(UC, &[4, 4, 0, 0]), now),
        vec![Out::Status(ProxyJoinStatus::Refused(
            ProxyResult::NOT_JOINED
        ))]
    );
    assert!(!l.joined());
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(JOIN))]);
}

/// A `PROXY` frame inside `DATA` other than the controller's own `INFO` and
/// `LEAVE` is neither relayed nor taken.
#[test]
fn other_proxy_frames_inside_data_are_ignored() {
    let now = Instant::now();
    let mut l = joined(now);
    let mut info_from_other = proxy(uid(9), &[7, 2]);
    info_from_other.extend_from_slice(&[0xEE; 16]);
    info_from_other[22..24].copy_from_slice(&18u16.to_le_bytes());
    let leave_from_other = proxy(uid(9), &[5]);
    let announce = proxy(UC, &[0, 2]);
    for (i, inner) in [info_from_other, leave_from_other, announce]
        .into_iter()
        .enumerate()
    {
        let data = from_controller(2 + i as u64, &inner);
        assert_eq!(l.receive(AT, &data, now), vec![], "{i}");
    }
    assert!(l.joined());
    assert_eq!(l.mesh_uid(), None);
}

/// A hello from the controller at another address starts a join there,
/// one at a time, keeping the session until it succeeds; then the session
/// moves.
#[test]
fn the_controller_is_followed_to_a_new_address() {
    let now = Instant::now();
    let mut l = joined(now);
    let hello = hello_from(UC);
    assert_eq!(l.overheard(AT, &hello, now, fixed), vec![], "same address");
    assert_eq!(
        l.overheard(MOVED, &hello_from(uid(9)), now, fixed),
        vec![],
        "another uid"
    );
    assert_eq!(
        l.overheard(MOVED, &hello, now, fixed),
        vec![Out::Send(MOVED, hex(JOIN))]
    );
    assert_eq!(
        l.overheard(MOVED, &hello, now, fixed),
        vec![],
        "a second join"
    );
    assert!(l.joined(), "the session went before the new one was up");
    assert_eq!(l.seal(&hex(HELLO)).ok().map(|(a, _)| a), Some(AT));

    let _ = l.receive(MOVED, &hex(CHALLENGE), now);
    let _ = l.receive(MOVED, &hex(RESULT_0), now);
    assert_eq!(l.seal(&hex(HELLO)).ok().map(|(a, _)| a), Some(MOVED));
    assert_eq!(
        l.receive(AT, &hex(INFO_SEALED), now),
        vec![],
        "the old address"
    );
}

/// Leaving seals a `LEAVE` and ends the session.
#[test]
fn leaving_seals_a_leave() {
    let mut l = joined(Instant::now());
    let (to, data) = l.leave().expect("a session to leave");
    assert_eq!(to, AT);
    let d2c = session_key(&key(), &nd(), &nc(), UD, UC, b"d2c");
    let inner = super::crypto::open(&d2c, 1, &data[..33], &data[33..]).expect("opens");
    assert_eq!(inner, proxy(UD, &[5]));
    assert!(!l.joined());
    assert_eq!(l.leave(), None);
}

/// Once followed, a session that ends is joined again at the new address.
#[test]
fn a_rejoin_goes_to_the_address_followed() {
    let now = Instant::now();
    let mut l = joined(now);
    let _ = l.overheard(MOVED, &hello_from(UC), now, fixed);
    let _ = l.receive(MOVED, &hex(CHALLENGE), now);
    let _ = l.receive(MOVED, &hex(RESULT_0), now);
    let lease_end = now + Duration::from_secs(60);
    assert_eq!(
        l.tick(lease_end, fixed),
        vec![
            Out::Status(ProxyJoinStatus::LeaseExpired),
            Out::Send(MOVED, hex(JOIN))
        ]
    );
}

/// A join that succeeds clears the backoff its address built up: the next
/// join there to fail waits 10 s again.
#[test]
fn a_join_that_succeeds_clears_the_backoff() {
    let mut at = Instant::now();
    let mut l = link();
    let _ = l.tick(at, fixed);
    for wait in [10, 20] {
        at += JOIN_TIMEOUT;
        let _ = l.tick(at, fixed);
        at += Duration::from_secs(wait);
        let _ = l.tick(at, fixed);
    }
    let _ = l.receive(AT, &hex(CHALLENGE), at);
    let _ = l.receive(AT, &hex(RESULT_0), at);
    assert!(l.joined());
    let _ = l.receive(AT, &from_controller(2, &proxy(UC, &[5])), at);
    assert_eq!(l.tick(at, fixed), vec![Out::Send(AT, hex(JOIN))]);
    at += JOIN_TIMEOUT;
    let _ = l.tick(at, fixed);
    assert_eq!(
        l.tick(at + Duration::from_secs(10), fixed),
        vec![Out::Send(AT, hex(JOIN))],
        "the backoff before the join that succeeded still counts"
    );
}

/// An `INFO` of another version is not read.
#[test]
fn only_a_version_2_info_is_read() {
    let now = Instant::now();
    let mut l = joined(now);
    let mut info = proxy(UC, &[7, 1]);
    info.extend_from_slice(MESH.as_bytes());
    info[22..24].copy_from_slice(&18u16.to_le_bytes());
    let _ = l.receive(AT, &from_controller(2, &info), now);
    assert_eq!(l.mesh_uid(), None);
}

/// A refusal from anywhere but the address being joined is not taken.
#[test]
fn a_refusal_from_elsewhere_is_not_taken() {
    let now = Instant::now();
    let mut l = link();
    let _ = l.tick(now, fixed);
    assert_eq!(l.receive(MOVED, &proxy(UC, &[4, 1, 0, 60]), now), vec![]);
    let _ = l.receive(AT, &hex(CHALLENGE), now);
    let _ = l.receive(AT, &hex(RESULT_0), now);
    assert!(l.joined(), "the join was abandoned");
}

/// A join to a new address that a hello started fails quietly while the
/// session holds, refused or unanswered, and is reported once none does.
#[test]
fn a_followed_join_fails_quietly_while_a_session_holds() {
    let now = Instant::now();
    let refusal = proxy(UC, &[4, 1, 0, 60]);
    let mut l = joined(now);
    judge_preset(&mut l, now);
    let _ = l.overheard(MOVED, &hello_from(UC), now, fixed);
    assert_eq!(l.receive(MOVED, &refusal, now), vec![], "refused");
    let later = now + Duration::from_secs(10);
    assert_eq!(
        l.overheard(MOVED, &hello_from(UC), later, fixed),
        vec![Out::Send(MOVED, hex(JOIN))]
    );
    assert_eq!(
        l.tick(later + JOIN_TIMEOUT - Duration::from_millis(1), fixed),
        vec![]
    );
    assert_eq!(l.tick(later + JOIN_TIMEOUT, fixed), vec![], "unanswered");
    assert!(l.joined());

    let mut l = link();
    let _ = l.overheard(MOVED, &hello_from(UC), now, fixed);
    assert_eq!(
        l.receive(MOVED, &refusal, now),
        vec![Out::Status(ProxyJoinStatus::Refused(
            ProxyResult::BAD_PROOF
        ))]
    );
}

/// What the controller says to a pairing request: `09`, then the status.
fn pair_status(status: u8) -> Vec<u8> {
    proxy(UC, &[9, status])
}

/// An unpaired link asks to pair, with the fixed request, and does not join.
#[test]
fn an_unpaired_link_asks_to_pair() {
    let now = Instant::now();
    let mut l = unpaired();
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(PAIR_REQUEST))]);
    assert_eq!(l.controller_key(), None);
}

/// Requests go every 5 s, every 60 s after the controller refused one, and
/// every 5 s again while it says it waits.
#[test]
fn pairing_requests_are_paced() {
    let now = Instant::now();
    let at = |s: u64| now + Duration::from_secs(s);
    let ask = vec![Out::Send(AT, hex(PAIR_REQUEST))];
    let mut l = unpaired();
    let _ = l.tick(now, fixed);
    assert_eq!(l.tick(at(4), fixed), vec![]);
    assert_eq!(l.tick(at(5), fixed), ask);
    assert_eq!(
        l.receive(AT, &pair_status(2), at(6)),
        vec![Out::Status(ProxyJoinStatus::Pairing(
            ProxyPairStatus::REJECTED
        ))]
    );
    assert_eq!(l.tick(at(65), fixed), vec![]);
    assert_eq!(l.tick(at(66), fixed), ask);
    let _ = l.receive(AT, &pair_status(1), at(67));
    assert_eq!(l.tick(at(71), fixed), vec![]);
    assert_eq!(l.tick(at(72), fixed), ask);
    assert_eq!(l.tick(at(77), fixed), ask);
}

/// Each answer is reported once until it changes.
#[test]
fn a_pairing_answer_is_reported_once() {
    let now = Instant::now();
    let mut l = unpaired();
    let _ = l.tick(now, fixed);
    let waiting = vec![Out::Status(ProxyJoinStatus::Pairing(
        ProxyPairStatus::WAITING,
    ))];
    assert_eq!(l.receive(AT, &pair_status(1), now), waiting);
    assert_eq!(l.receive(AT, &pair_status(1), now), vec![]);
    let _ = l.receive(AT, &pair_status(3), now);
    assert_eq!(l.receive(AT, &pair_status(1), now), waiting);
}

/// A controller silent for 10 s after the first request is reported once.
#[test]
fn a_silent_pairing_is_reported_once() {
    let now = Instant::now();
    let mut l = unpaired();
    let _ = l.tick(now, fixed);
    assert_eq!(
        l.tick(now + JOIN_TIMEOUT, fixed),
        vec![
            Out::Status(ProxyJoinStatus::NoAnswer),
            Out::Send(AT, hex(PAIR_REQUEST))
        ]
    );
    assert_eq!(
        l.tick(now + JOIN_TIMEOUT + Duration::from_secs(5), fixed),
        vec![Out::Send(AT, hex(PAIR_REQUEST))]
    );
}

/// Pairing stops unapproved after 10 minutes, and asks again only when told.
#[test]
fn pairing_stops_after_ten_minutes() {
    let now = Instant::now();
    let mut l = unpaired();
    let _ = l.tick(now, fixed);
    let _ = l.receive(AT, &pair_status(1), now);
    let end = now + Duration::from_secs(600);
    assert_eq!(
        l.tick(end - Duration::from_secs(5), fixed),
        vec![Out::Send(AT, hex(PAIR_REQUEST))]
    );
    assert_eq!(
        l.tick(end, fixed),
        vec![Out::Status(ProxyJoinStatus::PairingExpired)]
    );
    assert_eq!(l.tick(end + Duration::from_secs(60), fixed), vec![]);
    assert_eq!(
        l.receive(AT, &hex(APPROVED), end),
        vec![],
        "approved after it stopped"
    );
    l.pair_again(end);
    assert_eq!(l.tick(end, fixed), vec![Out::Send(AT, hex(PAIR_REQUEST))]);
}

/// A controller that speaks another version stops pairing at once.
#[test]
fn an_unknown_version_stops_pairing() {
    let now = Instant::now();
    let mut l = unpaired();
    let _ = l.tick(now, fixed);
    let _ = l.receive(AT, &pair_status(5), now);
    assert_eq!(l.tick(now + Duration::from_secs(120), fixed), vec![]);
}

/// An approval with the controller's proof pins its key and joins.
#[test]
fn an_approval_pins_the_key_and_joins() {
    let now = Instant::now();
    let mut l = unpaired();
    let _ = l.tick(now, fixed);
    assert_eq!(
        l.receive(AT, &hex(APPROVED), now),
        vec![Out::Status(ProxyJoinStatus::Paired {
            controller_key: pc()
        })]
    );
    assert_eq!(l.controller_key(), Some(pc()));
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(JOIN))]);
    assert_eq!(
        l.receive(AT, &hex(CHALLENGE), now),
        vec![Out::Send(AT, hex(PROOF))]
    );
    let _ = l.receive(AT, &hex(RESULT_0), now);
    assert!(l.joined());
}

/// An approval is not taken with a wrong proof, from elsewhere, or cut
/// short or long.
#[test]
fn an_approval_is_taken_only_with_its_proof() {
    let now = Instant::now();
    let mut forged = hex(APPROVED);
    let last = forged.len() - 1;
    forged[last] ^= 1;
    let approved = &hex(APPROVED)[FrameHeader::LEN..];
    let short = proxy(UC, &approved[..approved.len() - 1]);
    let long = proxy(UC, &[approved, &[0]].concat());
    let stub = proxy(UC, &[9, 0, 1, 2]);
    for (from, data) in [
        (AT, forged),
        (MOVED, hex(APPROVED)),
        (AT, short),
        (AT, long),
        (AT, stub),
    ] {
        let mut l = unpaired();
        let _ = l.tick(now, fixed);
        assert_eq!(l.receive(from, &data, now), vec![], "{from}");
        assert_eq!(l.controller_key(), None);
    }
}

/// An approval is not taken while paired.
#[test]
fn an_approval_is_not_taken_while_paired() {
    let now = Instant::now();
    let mut l = link();
    let _ = l.tick(now, fixed);
    assert_eq!(l.receive(AT, &hex(APPROVED), now), vec![]);
}

/// A revoked pairing asks again with the same key, and takes an approval
/// only for the pinned controller key, reporting another once.
#[test]
fn a_revoked_pairing_asks_again_for_the_pinned_key() {
    let now = Instant::now();
    let mut l = joined(now);
    assert_eq!(
        l.receive(AT, &proxy(UC, &[4, 6, 0, 0]), now),
        vec![Out::Status(ProxyJoinStatus::Refused(
            ProxyResult::NOT_PAIRED
        ))]
    );
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(PAIR_REQUEST))]);

    let other = [0x42u8; 32];
    let mut approval = proxy(UC, &[9, 0]);
    approval.extend_from_slice(&other);
    approval.extend_from_slice(&[0; 32]);
    approval[22..24].copy_from_slice(&66u16.to_le_bytes());
    let mismatch = vec![Out::Status(ProxyJoinStatus::KeyMismatch {
        controller_key: other,
    })];
    assert_eq!(l.receive(AT, &approval, now), mismatch);
    assert_eq!(l.receive(AT, &approval, now), vec![], "reported again");
    assert_eq!(l.controller_key(), Some(pc()));

    let _ = l.receive(AT, &hex(APPROVED), now);
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(JOIN))]);
}

/// A join refused as not paired starts pairing, with a fresh 10 minutes.
#[test]
fn a_join_refused_as_not_paired_starts_pairing() {
    let now = Instant::now();
    let mut l = link();
    let _ = l.tick(now, fixed);
    let _ = l.receive(AT, &proxy(UC, &[4, 6, 0, 0]), now);
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(PAIR_REQUEST))]);
}

/// A controller full of joined drivers is joined again after 60 s.
#[test]
fn a_full_controller_is_joined_again_after_a_minute() {
    let now = Instant::now();
    let mut l = link();
    let _ = l.tick(now, fixed);
    let _ = l.receive(AT, &hex(CHALLENGE), now);
    assert_eq!(
        l.receive(AT, &proxy(UC, &[4, 7, 0, 0]), now),
        vec![Out::Status(ProxyJoinStatus::Refused(ProxyResult::FULL))]
    );
    assert_eq!(l.tick(now + Duration::from_secs(59), fixed), vec![]);
    assert_eq!(
        l.tick(now + Duration::from_secs(60), fixed),
        vec![Out::Send(AT, hex(JOIN))]
    );
}

/// The controller's announcement on the mesh ports says its key, and is
/// taken only from its uid and address.
#[test]
fn the_announcement_says_the_controllers_key() {
    let now = Instant::now();
    let mut l = unpaired();
    assert_eq!(l.overheard(MOVED, &hex(ANNOUNCE), now, fixed), vec![]);
    let mut other = hex(ANNOUNCE);
    other[4] ^= 1;
    assert_eq!(l.overheard(AT, &other, now, fixed), vec![]);
    assert_eq!(l.controller_key(), None);
    assert_eq!(l.overheard(AT, &hex(ANNOUNCE), now, fixed), vec![]);
    assert_eq!(l.controller_key(), Some(pc()));
}

/// An announcement of another key while one is pinned is reported once and
/// never taken.
#[test]
fn an_announced_key_never_replaces_the_pinned_one() {
    let now = Instant::now();
    let mut l = link();
    let mut announce = proxy(UC, &[0, 2]);
    announce.extend_from_slice(&[0x42; 32]);
    announce[22..24].copy_from_slice(&34u16.to_le_bytes());
    assert_eq!(
        l.overheard(AT, &announce, now, fixed),
        vec![Out::Status(ProxyJoinStatus::KeyMismatch {
            controller_key: [0x42; 32]
        })]
    );
    assert_eq!(l.overheard(AT, &announce, now, fixed), vec![]);
    assert_eq!(l.controller_key(), Some(pc()));
}

/// A controller announcing another version of the proxy is reported once
/// as outdated.
#[test]
fn an_outdated_controller_is_reported_once() {
    let now = Instant::now();
    let mut l = unpaired();
    let v1 = proxy(UC, &[0, 1]);
    assert_eq!(
        l.overheard(AT, &v1, now, fixed),
        vec![Out::Status(ProxyJoinStatus::Outdated)]
    );
    assert_eq!(l.overheard(AT, &v1, now, fixed), vec![]);
}

/// A pinned key that makes no pairing key makes no link.
#[test]
fn a_low_order_pinned_key_makes_no_link() {
    assert!(config(Some([0; 32])).link(UD).is_none());
}

/// A pairing request out of its bounds makes no link.
#[test]
fn a_request_out_of_bounds_makes_no_link() {
    let cases: [fn(&mut ProxyConfig); 13] = [
        |c| c.name = String::new(),
        |c| c.name = "n".repeat(33),
        |c| c.application = "a".repeat(33),
        |c| c.version = "v".repeat(17),
        |c| c.host = "h".repeat(33),
        |c| "dri\nver".clone_into(&mut c.name),
        |c| "dri\u{7f}ver".clone_into(&mut c.application),
        |c| "caf\u{9f}".clone_into(&mut c.version),
        |c| "h\u{1f}st".clone_into(&mut c.host),
        |c| "\u{80}".clone_into(&mut c.name),
        |c| "\u{100}".clone_into(&mut c.name),
        |c| "\u{20ac}".clone_into(&mut c.name),
        |c| c.name = "\u{e9}".repeat(33),
    ];
    for (i, change) in cases.iter().enumerate() {
        let mut c = config(None);
        change(&mut c);
        assert!(c.link(UD).is_none(), "case {i}");
    }
    let mut c = config(None);
    c.name = "n".repeat(32);
    c.version = "v".repeat(16);
    assert!(c.link(UD).is_some(), "at the bounds");
    for ends in [" ~", "\u{a0}\u{ff}"] {
        let mut c = config(None);
        ends.clone_into(&mut c.name);
        assert!(c.link(UD).is_some(), "at the ends of {ends:?}");
    }
    let mut c = config(None);
    c.name = "\u{e9}".repeat(32);
    assert!(
        c.link(UD).is_some(),
        "32 characters of two UTF-8 bytes each"
    );
}

/// A pairing text goes out in Latin-1: one byte per character, counted
/// in characters.
#[test]
fn a_pairing_text_goes_out_in_latin1() {
    let mut c = config(None);
    "Caf\u{e9} \u{ff}".clone_into(&mut c.name);
    let request = c.pair_request().expect("printable Latin-1");
    let name = &request[2 + 32..];
    assert_eq!(&name[..7], &[6, b'C', b'a', b'f', 0xE9, b' ', 0xFF]);
}

/// Asking to pair again does nothing while paired or while pairing asks.
#[test]
fn pairing_again_waits_for_pairing_to_stop() {
    let now = Instant::now();
    let mut l = link();
    l.pair_again(now);
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(JOIN))]);

    let mut l = unpaired();
    let _ = l.tick(now, fixed);
    l.pair_again(now + Duration::from_secs(1));
    assert_eq!(l.tick(now + Duration::from_secs(1), fixed), vec![]);
}

/// A followed join refused as not paired while the session holds does not
/// start pairing: anyone can send that hello, and that refusal.
#[test]
fn a_followed_join_refused_as_not_paired_keeps_the_pairing() {
    let now = Instant::now();
    let mut l = joined(now);
    let _ = l.overheard(MOVED, &hello_from(UC), now, fixed);
    assert_eq!(l.receive(MOVED, &proxy(UC, &[4, 6, 0, 0]), now), vec![]);
    let _ = l.receive(AT, &from_controller(2, &proxy(UC, &[5])), now);
    assert_eq!(l.tick(now, fixed), vec![Out::Send(AT, hex(JOIN))]);
}

/// An approval under a low-order controller key is dropped, even with the
/// proof anyone can forge for it: the X25519 shared secret is then all
/// zeros whatever the driver's secret, so the pairing key is public.
#[test]
fn an_approval_under_a_low_order_key_is_dropped() {
    use hkdf::Hkdf;
    use sha2::Sha256;

    let pd = super::crypto::public_key(&secret());
    let low = [0u8; 32];
    let mut salt = pd.to_vec();
    salt.extend_from_slice(&low);
    let info = [&b"mxr-proxy-pair"[..], UD.as_bytes(), UC.as_bytes()].concat();
    let mut public = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&salt), &[0u8; 32])
        .expand(&info, &mut public)
        .expect("32 bytes");
    let mut approval = vec![9, 0];
    approval.extend_from_slice(&low);
    approval.extend_from_slice(&super::crypto::paired_proof(&public, UD, UC));

    let now = Instant::now();
    let mut l = unpaired();
    let _ = l.tick(now, fixed);
    assert_eq!(l.receive(AT, &proxy(UC, &approval), now), vec![]);
    assert_eq!(l.controller_key(), None);
}

/// The live preview's sub-ops, byte for byte as mx-remote-python builds them
/// for a unit 10×16 and relay port 50000. Its builder and this one are two
/// readings of one layout: they rule out a slip, not a shared misreading.
mod preview {
    use super::super::link::{preview_close, preview_open, PreviewAnswer, PreviewKey};
    use super::*;
    use std::net::SocketAddrV4;

    const UNIT: DeviceUid = DeviceUid::from_array([0x10; 16]);
    const OPEN: &str = "0a0310101010101010101010101010101010c350";
    const CLOSE: &str = "0c0310101010101010101010101010101010";
    const KEY_ENCRYPTED: &str = "0b0310101010101010101010101010101010\
        0000ef010203c368a1a2a3a4a5a6a7a8b0b1b2b3b4b5b6b7b8b9babbbcbdbebf\
        00000007c1c2c3c4c5c6c7c801d0d1d2d3d4d5d6d7d8d9dadbdcdddedf";
    const KEY_UNKNOWN_UNIT: &str = "0b03101010101010101010101010101010100200000000000000";

    #[test]
    fn open_and_close_are_built_byte_for_byte() {
        assert_eq!(preview_open(UNIT, 50000), hex(OPEN));
        assert_eq!(preview_close(UNIT), hex(CLOSE));
    }

    /// `PREVIEW_KEY` from the controller, sealed in `DATA`, and what the link
    /// makes of it.
    fn answered(payload: &[u8], sender: DeviceUid) -> Vec<Out> {
        let now = Instant::now();
        let mut l = joined(now);
        l.receive(AT, &from_controller(1, &proxy(sender, payload)), now)
    }

    #[test]
    fn an_encrypted_answer_reads_field_for_field() {
        let expected = PreviewAnswer {
            unit: UNIT,
            status: 0,
            relayed: false,
            group: Some(SocketAddrV4::new(Ipv4Addr::new(239, 1, 2, 3), 50024)),
            key: Some(PreviewKey {
                key_id: core::array::from_fn(|i| 0xA1 + i as u8),
                key_generator: core::array::from_fn(|i| 0xB0 + i as u8),
                key_version: 7,
                iv: core::array::from_fn(|i| 0xC1 + i as u8),
                full_id: 1,
                stream_key: core::array::from_fn(|i| 0xD0 + i as u8),
            }),
        };
        assert_eq!(
            answered(&hex(KEY_ENCRYPTED), UC),
            vec![Out::Preview(AT, expected)]
        );
    }

    #[test]
    fn an_answer_with_no_group_has_none() {
        let outs = answered(&hex(KEY_UNKNOWN_UNIT), UC);
        let [Out::Preview(_, a)] = &outs[..] else {
            panic!("not taken: {outs:?}");
        };
        assert_eq!(
            (a.status, a.relayed, a.group, a.key),
            (2, false, None, None)
        );
    }

    /// Taken only from the controller's uplink uid, at version 3, and whole.
    #[test]
    fn an_answer_is_taken_only_whole_from_the_controller() {
        let encrypted = hex(KEY_ENCRYPTED);
        assert_eq!(answered(&encrypted, uid(0x77)), vec![], "another sender");
        let mut v2 = encrypted.clone();
        v2[1] = 2;
        assert_eq!(answered(&v2, UC), vec![], "version 2");
        let short = &encrypted[..encrypted.len() - 1];
        assert_eq!(answered(short, UC), vec![], "cut short");
        let mut relayed = hex(KEY_UNKNOWN_UNIT);
        relayed[19] = 1;
        let outs = answered(&relayed, UC);
        assert!(matches!(&outs[..], [Out::Preview(_, a)] if a.relayed));
    }

    /// A driver sends both sealed, inside `DATA`.
    #[test]
    fn open_goes_sealed() {
        let now = Instant::now();
        let mut l = joined(now);
        let (at, datagram) = l.seal_proxy(&preview_open(UNIT, 50000)).expect("joined");
        assert_eq!(at, AT);
        let d2c = session_key(&key(), &nd(), &nc(), UD, UC, b"d2c");
        let counter = u64::from_be_bytes(datagram[25..33].try_into().expect("8"));
        let inner = super::super::crypto::open(&d2c, counter, &datagram[..33], &datagram[33..])
            .expect("opens");
        assert_eq!(inner, proxy(UD, &hex(OPEN)));
    }
}

mod preset {
    use super::super::link::{preset_set, PresetReport};
    use super::super::{
        ProxyAes67Output, ProxyAes67OutputState, ProxyMeshPreset, ProxyPresetStatus,
    };
    use super::*;

    /// AES67, with 0x10.. as output 0x0102 pending and 0x20.. as output 3
    /// unrouted.
    const PRESET: &str = "0f040202\
        10101010101010101010101010101010010201\
        20202020202020202020202020202020000303";

    fn aes67() -> PresetReport {
        let output = |n, bay, state| ProxyAes67Output {
            unit: DeviceUid::from_array([n; 16]),
            bay,
            state,
        };
        PresetReport {
            preset: Some(ProxyMeshPreset::AES67),
            outputs: vec![
                output(0x10, 0x0102, ProxyAes67OutputState::PENDING),
                output(0x20, 3, ProxyAes67OutputState::UNROUTED),
            ],
            supported: Some(true),
        }
    }

    fn none() -> PresetReport {
        PresetReport {
            supported: Some(false),
            ..PresetReport::default()
        }
    }

    fn sent(l: &mut Link, counter: u64, payload: &[u8], now: Instant) -> Vec<Out> {
        l.receive(AT, &from_controller(counter, &proxy(UC, payload)), now)
    }

    fn at(now: Instant, millis: u64) -> Instant {
        now + Duration::from_millis(millis)
    }

    #[test]
    fn a_change_is_built_byte_for_byte() {
        assert_eq!(preset_set(ProxyMeshPreset::ONEIP), [13, 4, 1]);
        assert_eq!(preset_set(ProxyMeshPreset::AES67), [13, 4, 2]);
    }

    /// Reported once, however often the controller repeats it.
    #[test]
    fn a_report_reads_field_for_field_and_tells_changes_alone() {
        let now = Instant::now();
        let mut l = joined(now);
        assert_eq!(l.preset(), &PresetReport::default());
        assert_eq!(sent(&mut l, 1, &hex(PRESET), now), [Out::Preset(aes67())]);
        assert_eq!(l.preset(), &aes67());
        assert_eq!(sent(&mut l, 2, &hex(PRESET), now), []);
        let mut moved = hex(PRESET);
        moved[22] = 0;
        assert_eq!(sent(&mut l, 3, &moved, now).len(), 1, "an output's state");
        assert_eq!(l.tick(at(now, 6000), fixed), [], "it is supported");
    }

    /// Taken from the controller alone, at version 4, and whole.
    #[test]
    fn a_report_or_answer_is_taken_only_whole_from_the_controller() {
        let now = Instant::now();
        let mut l = joined(now);
        let preset = hex(PRESET);
        let mut counter = 0;
        let mut takes = |sender, payload: &[u8]| {
            counter += 1;
            let f = from_controller(counter, &proxy(sender, payload));
            l.receive(AT, &f, now).len()
        };
        assert_eq!(takes(UC, &preset[..preset.len() - 1]), 0, "cut short");
        assert_eq!(takes(uid(0x77), &preset), 0, "another sender");
        let mut v3 = preset.clone();
        v3[1] = 3;
        assert_eq!(takes(UC, &v3), 0, "version 3");
        assert_eq!(takes(UC, &[14, 4, 2]), 0, "an answer cut short");
        assert_eq!(takes(UC, &[14, 3, 2, 0]), 0, "an answer at version 3");
        assert_eq!(takes(UC, &[15, 4, 0, 0]), 1, "no outputs");
    }

    #[test]
    fn an_answer_names_its_preset() {
        let now = Instant::now();
        assert_eq!(
            sent(&mut joined(now), 1, &[14, 4, 2, 4], now),
            [Out::PresetResult(
                ProxyMeshPreset::AES67,
                ProxyPresetStatus::PARTLY
            )]
        );
    }

    /// A controller that reports nothing within 5 s of a join has none, and
    /// one that reports later has it after all.
    #[test]
    fn a_silent_controller_has_no_preset() {
        let now = Instant::now();
        let mut l = joined(now);
        assert_eq!(l.tick(at(now, 4900), fixed), []);
        assert_eq!(l.preset().supported, None);
        assert_eq!(l.tick(at(now, 5000), fixed), [Out::Preset(none())]);
        assert_eq!(l.tick(at(now, 6000), fixed), [], "told once");
        assert_eq!(
            sent(&mut l, 1, &hex(PRESET), at(now, 7000)),
            [Out::Preset(aes67())]
        );
    }

    /// The next join judges it again, and keeps what was reported until then.
    #[test]
    fn a_new_join_keeps_the_report_until_it_is_judged() {
        let now = Instant::now();
        let mut l = joined(now);
        sent(&mut l, 1, &hex(PRESET), now);
        sent(&mut l, 2, &[5], now);
        assert!(!l.joined());
        assert_eq!(l.preset(), &aes67(), "without a session");

        let again = at(now, 20_000);
        let _ = l.tick(again, fixed);
        let _ = l.receive(AT, &hex(CHALLENGE), again);
        let _ = l.receive(AT, &hex(RESULT_0), again);
        assert!(l.joined());
        assert_eq!(l.tick(at(again, 4900), fixed), []);
        assert_eq!(l.preset(), &aes67());
        assert_eq!(l.tick(at(again, 5000), fixed), [Out::Preset(none())]);
    }

    /// Nothing is judged while no session is up.
    #[test]
    fn a_session_that_ended_judges_nothing() {
        let now = Instant::now();
        let mut l = joined(now);
        sent(&mut l, 1, &[5], now);
        let outs = l.tick(at(now, 5000), fixed);
        assert!(
            !outs.iter().any(|o| matches!(o, Out::Preset(_))),
            "{outs:?}"
        );
    }
}
