//! A visible niri inside the user's Wayland session. Only the compositor
//! gets the parent display. Never send IPC to an inherited NIRI_SOCKET.
use crate::core::*;
use crate::desktop::Display;
use std::collections::BTreeMap;
use std::io::{Seek, SeekFrom};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::FileTypeExt;

const BTN_LEFT: u32 = 0x110;

const XKB_US_KEYMAP: &[u8] = concat!(
    "xkb_keymap {\n",
    "xkb_keycodes \"evdev\" {\n",
    "  minimum = 8; maximum = 255;\n",
    "  <ESC> = 9; <AE01> = 10; <AE02> = 11; <AE03> = 12; <AE04> = 13;\n",
    "  <AE05> = 14; <AE06> = 15; <AE07> = 16; <AE08> = 17; <AE09> = 18;\n",
    "  <AE10> = 19; <AE11> = 20; <AE12> = 21; <BKSP> = 22; <TAB> = 23;\n",
    "  <AD01> = 24; <AD02> = 25; <AD03> = 26; <AD04> = 27; <AD05> = 28;\n",
    "  <AD06> = 29; <AD07> = 30; <AD08> = 31; <AD09> = 32; <AD10> = 33;\n",
    "  <AD11> = 34; <AD12> = 35; <RTRN> = 36; <LCTL> = 37;\n",
    "  <AC01> = 38; <AC02> = 39; <AC03> = 40; <AC04> = 41; <AC05> = 42;\n",
    "  <AC06> = 43; <AC07> = 44; <AC08> = 45; <AC09> = 46; <AC10> = 47;\n",
    "  <AC11> = 48; <TLDE> = 49; <LFSH> = 50; <BKSL> = 51;\n",
    "  <AB01> = 52; <AB02> = 53; <AB03> = 54; <AB04> = 55; <AB05> = 56;\n",
    "  <AB06> = 57; <AB07> = 58; <AB08> = 59; <AB09> = 60; <AB10> = 61;\n",
    "  <LALT> = 64; <SPCE> = 65; <HOME> = 110; <UP> = 111; <LEFT> = 113;\n",
    "  <RGHT> = 114; <END> = 115; <DOWN> = 116; <DELE> = 119; <LWIN> = 133;\n",
    "};\n",
    "xkb_types \"minimal\" {\n",
    "  virtual_modifiers Alt, Super;\n",
    "  type \"ONE_LEVEL\" { modifiers = none; level_name[Level1] = \"Any\"; };\n",
    "  type \"TWO_LEVEL\" { modifiers = Shift; map[Shift] = Level2; level_name[Level1] = \"Base\"; level_name[Level2] = \"Shift\"; };\n",
    "};\n",
    "xkb_compatibility \"minimal\" { interpret Any+AnyOf(all) { action = SetMods(modifiers=modMapMods); }; };\n",
    "xkb_symbols \"us\" {\n",
    "  key <ESC>  { [ Escape ] };\n",
    "  key <AE01> { [ 1, exclam ] }; key <AE02> { [ 2, at ] };\n",
    "  key <AE03> { [ 3, numbersign ] }; key <AE04> { [ 4, dollar ] };\n",
    "  key <AE05> { [ 5, percent ] }; key <AE06> { [ 6, asciicircum ] };\n",
    "  key <AE07> { [ 7, ampersand ] }; key <AE08> { [ 8, asterisk ] };\n",
    "  key <AE09> { [ 9, parenleft ] }; key <AE10> { [ 0, parenright ] };\n",
    "  key <AE11> { [ minus, underscore ] }; key <AE12> { [ equal, plus ] };\n",
    "  key <BKSP> { [ BackSpace ] }; key <TAB> { [ Tab ] };\n",
    "  key <AD01> { [ q, Q ] }; key <AD02> { [ w, W ] }; key <AD03> { [ e, E ] };\n",
    "  key <AD04> { [ r, R ] }; key <AD05> { [ t, T ] }; key <AD06> { [ y, Y ] };\n",
    "  key <AD07> { [ u, U ] }; key <AD08> { [ i, I ] }; key <AD09> { [ o, O ] };\n",
    "  key <AD10> { [ p, P ] }; key <AD11> { [ bracketleft, braceleft ] };\n",
    "  key <AD12> { [ bracketright, braceright ] }; key <RTRN> { [ Return ] };\n",
    "  key <LCTL> { [ Control_L ] };\n",
    "  key <AC01> { [ a, A ] }; key <AC02> { [ s, S ] }; key <AC03> { [ d, D ] };\n",
    "  key <AC04> { [ f, F ] }; key <AC05> { [ g, G ] }; key <AC06> { [ h, H ] };\n",
    "  key <AC07> { [ j, J ] }; key <AC08> { [ k, K ] }; key <AC09> { [ l, L ] };\n",
    "  key <AC10> { [ semicolon, colon ] }; key <AC11> { [ apostrophe, quotedbl ] };\n",
    "  key <TLDE> { [ grave, asciitilde ] }; key <LFSH> { [ Shift_L ] };\n",
    "  key <BKSL> { [ backslash, bar ] };\n",
    "  key <AB01> { [ z, Z ] }; key <AB02> { [ x, X ] }; key <AB03> { [ c, C ] };\n",
    "  key <AB04> { [ v, V ] }; key <AB05> { [ b, B ] }; key <AB06> { [ n, N ] };\n",
    "  key <AB07> { [ m, M ] }; key <AB08> { [ comma, less ] };\n",
    "  key <AB09> { [ period, greater ] }; key <AB10> { [ slash, question ] };\n",
    "  key <LALT> { [ Alt_L ] }; key <SPCE> { [ space ] };\n",
    "  key <HOME> { [ Home ] }; key <UP> { [ Up ] }; key <LEFT> { [ Left ] };\n",
    "  key <RGHT> { [ Right ] }; key <END> { [ End ] }; key <DOWN> { [ Down ] };\n",
    "  key <DELE> { [ Delete ] }; key <LWIN> { [ Super_L ] };\n",
    "  modifier_map Shift { <LFSH> };\n",
    "  modifier_map Control { <LCTL> };\n",
    "  modifier_map Mod1 { <LALT> };\n",
    "  modifier_map Mod4 { <LWIN> };\n",
    "};\n",
    "};\n\0",
).as_bytes();

pub struct Nested {
    child: Child,
    display: PathBuf,
    ipc: PathBuf,
}

impl Drop for Nested {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn parent_display() -> Result<PathBuf> {
    let name = PathBuf::from(
        env::var_os("WAYLAND_DISPLAY").context("WAYLAND_DISPLAY required for nested niri")?,
    );
    let path = if name.is_absolute() {
        name
    } else {
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").context("missing parent runtime")?).join(name)
    };
    ensure!(
        path.is_absolute() && path.metadata()?.file_type().is_socket(),
        "invalid parent Wayland socket"
    );
    Ok(path)
}

fn bind_client(cmd: &mut Command, display: &Path) {
    for key in [
        "DISPLAY",
        "XAUTHORITY",
        "NIRI_SOCKET",
        "WAYLAND_SOCKET",
        "DBUS_SESSION_BUS_ADDRESS",
    ] {
        cmd.env_remove(key);
    }
    cmd.env("WAYLAND_DISPLAY", display)
        .env("XDG_SESSION_TYPE", "wayland")
        .env("GDK_BACKEND", "wayland")
        .env("QT_QPA_PLATFORM", "wayland")
        .env("WINIT_UNIX_BACKEND", "wayland")
        .env("SDL_VIDEODRIVER", "wayland")
        .env("SDL_VIDEO_DRIVER", "wayland");
}

fn request(socket: UnixStream, msg: V) -> Result<V> {
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    exchange(&socket, &socket, msg)
}
fn exchange(mut writer: impl Write, reader: impl Read, msg: V) -> Result<V> {
    writeln!(writer, "{msg}")?;
    let reply = frame(reader)?;
    reply
        .get("Ok")
        .cloned()
        .with_context(|| format!("niri IPC error: {}", reply["Err"]))
}

fn wl_msg(obj: u32, op: u16, payload: &[u8]) -> Vec<u8> {
    let size = (8 + payload.len()) as u32;
    let mut buf = Vec::with_capacity(size as usize);
    buf.extend_from_slice(&obj.to_ne_bytes());
    buf.extend_from_slice(&((size << 16) | u32::from(op)).to_ne_bytes());
    buf.extend_from_slice(payload);
    buf
}

fn wl_str(s: &str) -> Vec<u8> {
    let len = (s.len() + 1) as u32;
    let pad = (4 - (len as usize % 4)) % 4;
    let mut buf = Vec::with_capacity(4 + len as usize + pad);
    buf.extend_from_slice(&len.to_ne_bytes());
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    buf.resize(buf.len() + pad, 0);
    buf
}

fn wl_u32s(vals: &[u32]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(vals.len() * 4);
    for v in vals {
        buf.extend_from_slice(&v.to_ne_bytes());
    }
    buf
}

fn wl_wait_sync(
    stream: &mut UnixStream,
    buf: &mut Vec<u8>,
    sync_id: u32,
    mut on_event: impl FnMut(u32, u16, &[u8]),
) -> Result<()> {
    let mut tmp = [0u8; 4096];
    loop {
        while buf.len() >= 8 {
            let obj = u32::from_ne_bytes(buf[0..4].try_into().unwrap());
            let word = u32::from_ne_bytes(buf[4..8].try_into().unwrap());
            let size = (word >> 16) as usize;
            let op = (word & 0xffff) as u16;
            ensure!(size >= 8, "invalid Wayland message size");
            if buf.len() < size {
                break;
            }
            let body = buf[8..size].to_vec();
            buf.drain(..size);
            if obj == 1 && op == 0 {
                bail!("Wayland protocol error from nested compositor");
            }
            if obj == sync_id && op == 0 {
                return Ok(());
            }
            on_event(obj, op, &body);
        }
        let n = stream.read(&mut tmp)?;
        ensure!(n > 0, "nested Wayland display disconnected");
        buf.extend_from_slice(&tmp[..n]);
    }
}

type WlGlobals = BTreeMap<String, (u32, u32)>;

fn wl_globals(stream: &mut UnixStream) -> Result<(WlGlobals, Vec<u8>)> {
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut out = wl_msg(1, 1, &wl_u32s(&[2])); // wl_display.get_registry(2)
    out.extend_from_slice(&wl_msg(1, 0, &wl_u32s(&[3]))); // wl_display.sync(3)
    stream.write_all(&out)?;
    let mut globals = BTreeMap::new();
    let mut buf = Vec::new();
    wl_wait_sync(stream, &mut buf, 3, |obj, op, body| {
        if obj == 2 && op == 0 && body.len() >= 12 {
            let name = u32::from_ne_bytes(body[0..4].try_into().unwrap());
            let slen = u32::from_ne_bytes(body[4..8].try_into().unwrap()) as usize;
            let pad = (4 - (slen % 4)) % 4;
            if slen > 0 && 8 + slen + pad + 4 <= body.len() {
                let iface = String::from_utf8_lossy(&body[8..8 + slen - 1]).into_owned();
                let ver =
                    u32::from_ne_bytes(body[8 + slen + pad..12 + slen + pad].try_into().unwrap());
                globals.insert(iface, (name, ver));
            }
        }
    })?;
    Ok((globals, buf))
}

fn virtual_pointer_click(
    mut stream: UnixStream,
    x_scaled: u32,
    y_scaled: u32,
    x_ext: u32,
    y_ext: u32,
) -> Result<()> {
    let (globals, mut buf) = wl_globals(&mut stream)?;
    let &(mgr_name, mgr_ver) = globals
        .get("zwlr_virtual_pointer_manager_v1")
        .context("nested compositor lacks zwlr_virtual_pointer_manager_v1")?;
    let mut bind = wl_u32s(&[mgr_name]);
    bind.extend_from_slice(&wl_str("zwlr_virtual_pointer_manager_v1"));
    bind.extend_from_slice(&wl_u32s(&[mgr_ver.min(2), 4]));

    let mut out = Vec::new();
    out.extend_from_slice(&wl_msg(2, 0, &bind)); // wl_registry.bind -> id 4
    out.extend_from_slice(&wl_msg(4, 0, &wl_u32s(&[0, 5]))); // create_virtual_pointer(seat=0, id=5)
    out.extend_from_slice(&wl_msg(
        5,
        1,
        &wl_u32s(&[1, x_scaled, y_scaled, x_ext, y_ext]),
    )); // motion_absolute
    out.extend_from_slice(&wl_msg(5, 4, &[])); // frame
    out.extend_from_slice(&wl_msg(5, 2, &wl_u32s(&[2, BTN_LEFT, 1]))); // button press
    out.extend_from_slice(&wl_msg(5, 4, &[])); // frame
    out.extend_from_slice(&wl_msg(5, 2, &wl_u32s(&[3, BTN_LEFT, 0]))); // button release
    out.extend_from_slice(&wl_msg(5, 4, &[])); // frame
    out.extend_from_slice(&wl_msg(5, 8, &[])); // vptr.destroy
    out.extend_from_slice(&wl_msg(4, 1, &[])); // mgr.destroy
    out.extend_from_slice(&wl_msg(1, 0, &wl_u32s(&[6]))); // wl_display.sync(6)
    stream.write_all(&out)?;
    wl_wait_sync(&mut stream, &mut buf, 6, |_, _, _| {})?;
    Ok(())
}

fn create_memfd(name: &str, bytes: &[u8]) -> Result<OwnedFd> {
    let cname = std::ffi::CString::new(name)?;
    let fd = unsafe { libc::memfd_create(cname.as_ptr(), libc::MFD_CLOEXEC) };
    ensure!(fd >= 0, "memfd_create failed");
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut file = fs::File::from(owned);
    file.write_all(bytes)?;
    Ok(file.into())
}

fn wl_send_with_fd(stream: &UnixStream, data: &[u8], fd: &OwnedFd) -> Result<()> {
    let mut iov = libc::iovec {
        iov_base: data.as_ptr().cast_mut().cast(),
        iov_len: data.len(),
    };
    let mut cmsg_buf = [0u8; 64];
    let cmsg_len = unsafe { libc::CMSG_LEN(size_of::<i32>() as u32) } as usize;
    let cmsg_space = unsafe { libc::CMSG_SPACE(size_of::<i32>() as u32) } as usize;
    let mut hdr: libc::msghdr = unsafe { std::mem::zeroed() };
    hdr.msg_iov = &mut iov;
    hdr.msg_iovlen = 1;
    hdr.msg_control = cmsg_buf.as_mut_ptr().cast();
    hdr.msg_controllen = cmsg_space;
    unsafe {
        let cmsg = libc::CMSG_FIRSTHDR(&hdr);
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = cmsg_len;
        let raw_fd = fd.as_raw_fd();
        std::ptr::copy_nonoverlapping(
            (&raw_fd as *const i32).cast::<u8>(),
            libc::CMSG_DATA(cmsg),
            size_of::<i32>(),
        );
    }
    let n = unsafe { libc::sendmsg(stream.as_raw_fd(), &hdr, 0) };
    ensure!(n as usize == data.len(), "sendmsg with fd failed");
    Ok(())
}

fn parse_key_spec(spec: &str) -> Result<(u32, u32)> {
    let mut mods = 0u32;
    let mut parts: Vec<&str> = spec.split('+').collect();
    if spec.ends_with('+') && parts.len() >= 2 && parts.last() == Some(&"") {
        parts.pop();
        parts.pop();
        parts.push("+");
    }
    let key_part = parts.pop().context("empty key spec")?;
    for m in parts {
        match m.to_ascii_lowercase().as_str() {
            "shift" => mods |= 1,
            "ctrl" | "control" => mods |= 4,
            "alt" => mods |= 8,
            "super" | "meta" => mods |= 64,
            _ => bail!("unknown modifier {m}"),
        }
    }
    let (code, need_shift) = match key_part {
        "Escape" | "Esc" => (1, false),
        "1" => (2, false),
        "!" => (2, true),
        "2" => (3, false),
        "@" => (3, true),
        "3" => (4, false),
        "#" => (4, true),
        "4" => (5, false),
        "$" => (5, true),
        "5" => (6, false),
        "%" => (6, true),
        "6" => (7, false),
        "^" => (7, true),
        "7" => (8, false),
        "&" => (8, true),
        "8" => (9, false),
        "*" => (9, true),
        "9" => (10, false),
        "(" => (10, true),
        "0" => (11, false),
        ")" => (11, true),
        "-" => (12, false),
        "_" => (12, true),
        "=" => (13, false),
        "+" => (13, true),
        "BackSpace" | "Backspace" => (14, false),
        "Tab" => (15, false),
        "q" => (16, false),
        "Q" => (16, true),
        "w" => (17, false),
        "W" => (17, true),
        "e" => (18, false),
        "E" => (18, true),
        "r" => (19, false),
        "R" => (19, true),
        "t" => (20, false),
        "T" => (20, true),
        "y" => (21, false),
        "Y" => (21, true),
        "u" => (22, false),
        "U" => (22, true),
        "i" => (23, false),
        "I" => (23, true),
        "o" => (24, false),
        "O" => (24, true),
        "p" => (25, false),
        "P" => (25, true),
        "[" => (26, false),
        "{" => (26, true),
        "]" => (27, false),
        "}" => (27, true),
        "Return" | "Enter" => (28, false),
        "a" => (30, false),
        "A" => (30, true),
        "s" => (31, false),
        "S" => (31, true),
        "d" => (32, false),
        "D" => (32, true),
        "f" => (33, false),
        "F" => (33, true),
        "g" => (34, false),
        "G" => (34, true),
        "h" => (35, false),
        "H" => (35, true),
        "j" => (36, false),
        "J" => (36, true),
        "k" => (37, false),
        "K" => (37, true),
        "l" => (38, false),
        "L" => (38, true),
        ";" => (39, false),
        ":" => (39, true),
        "'" => (40, false),
        "\"" => (40, true),
        "`" => (41, false),
        "~" => (41, true),
        "\\" => (43, false),
        "|" => (43, true),
        "z" => (44, false),
        "Z" => (44, true),
        "x" => (45, false),
        "X" => (45, true),
        "c" => (46, false),
        "C" => (46, true),
        "v" => (47, false),
        "V" => (47, true),
        "b" => (48, false),
        "B" => (48, true),
        "n" => (49, false),
        "N" => (49, true),
        "m" => (50, false),
        "M" => (50, true),
        "," => (51, false),
        "<" => (51, true),
        "." => (52, false),
        ">" => (52, true),
        "/" => (53, false),
        "?" => (53, true),
        "space" | "Space" | " " => (57, false),
        "Home" => (102, false),
        "Up" => (103, false),
        "Left" => (105, false),
        "Right" => (106, false),
        "End" => (107, false),
        "Down" => (108, false),
        "Delete" => (111, false),
        _ => bail!("unsupported key {key_part}"),
    };
    if need_shift {
        mods |= 1;
    }
    Ok((code, mods))
}

const SHM_ARGB8888: u32 = 0;
const SHM_XRGB8888: u32 = 1;
const SHM_ABGR8888: u32 = 0x3432_4241; // 'AB24' -> [R, G, B, A]
const SHM_XBGR8888: u32 = 0x3432_4258; // 'XB24' -> [R, G, B, X]
const SHM_BGR888: u32 = 0x3432_4742; // 'BG24' -> [R, G, B] (24-bit)
const SHM_RGB888: u32 = 0x3432_4752; // 'RG24' -> [B, G, R] (24-bit)

fn shm_to_rgba(
    src: &[u8],
    width: u32,
    height: u32,
    stride: u32,
    y_invert: bool,
    fmt: u32,
) -> Result<Vec<u8>> {
    let (bpp, swap_rb, opaque) = match fmt {
        SHM_ARGB8888 => (4usize, true, false),
        SHM_XRGB8888 => (4, true, true),
        SHM_ABGR8888 => (4, false, false),
        SHM_XBGR8888 => (4, false, true),
        SHM_BGR888 => (3, false, true),
        SHM_RGB888 => (3, true, true),
        _ => bail!("unsupported shm format {fmt:#x}"),
    };
    let w = width as usize;
    let h = height as usize;
    let st = stride as usize;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let sy = if y_invert { h - 1 - y } else { y };
        let row = &src[sy * st..sy * st + w * bpp];
        let dst = &mut out[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            let si = x * bpp;
            let di = x * 4;
            if swap_rb {
                dst[di] = row[si + 2];
                dst[di + 1] = row[si + 1];
                dst[di + 2] = row[si];
            } else {
                dst[di] = row[si];
                dst[di + 1] = row[si + 1];
                dst[di + 2] = row[si + 2];
            }
            dst[di + 3] = if opaque { 255 } else { row[si + 3] };
        }
    }
    Ok(out)
}

fn wl_output_mode(mut stream: UnixStream) -> Result<(u32, u32, f64)> {
    let (globals, mut buf) = wl_globals(&mut stream)?;
    let &(out_name, out_ver) = globals
        .get("wl_output")
        .context("compositor lacks wl_output")?;
    let mut bind = wl_u32s(&[out_name]);
    bind.extend_from_slice(&wl_str("wl_output"));
    bind.extend_from_slice(&wl_u32s(&[out_ver.min(2), 4]));
    let mut req = wl_msg(2, 0, &bind);
    req.extend_from_slice(&wl_msg(1, 0, &wl_u32s(&[5]))); // sync(5)
    stream.write_all(&req)?;
    let (mut w, mut h, mut scale) = (0u32, 0u32, 1.0f64);
    wl_wait_sync(&mut stream, &mut buf, 5, |obj, op, body| {
        if obj == 4 && op == 1 && body.len() >= 16 {
            // wl_output.mode(flags, width, height, refresh)
            let flags = u32::from_ne_bytes(body[0..4].try_into().unwrap());
            let mw = u32::from_ne_bytes(body[4..8].try_into().unwrap());
            let mh = u32::from_ne_bytes(body[8..12].try_into().unwrap());
            if flags & 1 != 0 || w == 0 {
                w = mw;
                h = mh;
            }
        } else if obj == 4 && op == 3 && body.len() >= 4 {
            // wl_output.scale(factor)
            let s = u32::from_ne_bytes(body[0..4].try_into().unwrap());
            if s > 0 {
                scale = f64::from(s);
            }
        }
    })?;
    ensure!(w > 0 && h > 0, "headless output reported zero dimensions");
    Ok((w, h, scale))
}

fn wl_has_toplevel(mut stream: UnixStream) -> Result<bool> {
    let (globals, mut buf) = wl_globals(&mut stream)?;
    let Some(&(mgr_name, mgr_ver)) = globals.get("zwlr_foreign_toplevel_manager_v1") else {
        return Ok(false);
    };
    let mut bind = wl_u32s(&[mgr_name]);
    bind.extend_from_slice(&wl_str("zwlr_foreign_toplevel_manager_v1"));
    bind.extend_from_slice(&wl_u32s(&[mgr_ver.min(3), 4]));
    let mut req = wl_msg(2, 0, &bind);
    req.extend_from_slice(&wl_msg(1, 0, &wl_u32s(&[5]))); // sync(5)
    stream.write_all(&req)?;
    let mut count = 0usize;
    wl_wait_sync(&mut stream, &mut buf, 5, |obj, op, _| {
        if obj == 4 && op == 0 {
            count += 1;
        }
    })?;
    Ok(count > 0)
}

fn wl_screencopy_png(mut stream: UnixStream, path: &Path) -> Result<()> {
    let (globals, mut buf) = wl_globals(&mut stream)?;
    let &(shm_name, _) = globals.get("wl_shm").context("compositor lacks wl_shm")?;
    let &(out_name, out_ver) = globals
        .get("wl_output")
        .context("compositor lacks wl_output")?;
    let &(sc_name, sc_ver) = globals
        .get("zwlr_screencopy_manager_v1")
        .context("compositor lacks zwlr_screencopy_manager_v1")?;

    let mut req = Vec::new();
    let mut bind_shm = wl_u32s(&[shm_name]);
    bind_shm.extend_from_slice(&wl_str("wl_shm"));
    bind_shm.extend_from_slice(&wl_u32s(&[1, 4]));
    req.extend_from_slice(&wl_msg(2, 0, &bind_shm)); // wl_shm = 4

    let mut bind_out = wl_u32s(&[out_name]);
    bind_out.extend_from_slice(&wl_str("wl_output"));
    bind_out.extend_from_slice(&wl_u32s(&[out_ver.min(2), 5]));
    req.extend_from_slice(&wl_msg(2, 0, &bind_out)); // wl_output = 5

    let mut bind_sc = wl_u32s(&[sc_name]);
    bind_sc.extend_from_slice(&wl_str("zwlr_screencopy_manager_v1"));
    bind_sc.extend_from_slice(&wl_u32s(&[sc_ver.min(3), 6]));
    req.extend_from_slice(&wl_msg(2, 0, &bind_sc)); // screencopy_mgr = 6

    // capture_output(frame=7, overlay_cursor=0, output=5)
    req.extend_from_slice(&wl_msg(6, 0, &wl_u32s(&[7, 0, 5])));
    req.extend_from_slice(&wl_msg(1, 0, &wl_u32s(&[8]))); // sync(8)
    stream.write_all(&req)?;

    let mut fmt_info: Option<(u32, u32, u32, u32)> = None;
    wl_wait_sync(&mut stream, &mut buf, 8, |obj, op, body| {
        if obj == 7 && op == 0 && body.len() >= 16 {
            let fmt = u32::from_ne_bytes(body[0..4].try_into().unwrap());
            let w = u32::from_ne_bytes(body[4..8].try_into().unwrap());
            let h = u32::from_ne_bytes(body[8..12].try_into().unwrap());
            let stride = u32::from_ne_bytes(body[12..16].try_into().unwrap());
            if fmt_info.is_none()
                || matches!(
                    fmt,
                    SHM_ARGB8888
                        | SHM_XRGB8888
                        | SHM_ABGR8888
                        | SHM_XBGR8888
                        | SHM_BGR888
                        | SHM_RGB888
                )
            {
                fmt_info = Some((fmt, w, h, stride));
            }
        }
    })?;
    let (fmt, w, h, stride) = fmt_info.context("screencopy did not advertise a buffer")?;
    ensure!(
        matches!(
            fmt,
            SHM_ARGB8888 | SHM_XRGB8888 | SHM_ABGR8888 | SHM_XBGR8888 | SHM_BGR888 | SHM_RGB888
        ),
        "unsupported shm format {fmt:#x}"
    );
    let byte_len = (stride as usize)
        .checked_mul(h as usize)
        .context("buffer size overflow")?;
    let shm_fd = create_memfd("rig-verify-screencopy", &vec![0u8; byte_len])?;

    // wl_shm(4).create_pool(op=0, id=9, size=byte_len) with fd
    let pool_msg = wl_msg(4, 0, &wl_u32s(&[9, byte_len as u32]));
    wl_send_with_fd(&stream, &pool_msg, &shm_fd)?;

    let mut copy_req = Vec::new();
    // wl_shm_pool(9).create_buffer(op=0, id=10, offset=0, width, height, stride, format)
    copy_req.extend_from_slice(&wl_msg(9, 0, &wl_u32s(&[10, 0, w, h, stride, fmt])));
    // zwlr_screencopy_frame_v1(7).copy(op=0, buffer=10)
    copy_req.extend_from_slice(&wl_msg(7, 0, &wl_u32s(&[10])));
    stream.write_all(&copy_req)?;

    let mut flags = 0u32;
    let mut ready = false;
    let mut failed = false;
    let mut tmp = [0u8; 4096];
    let start = Instant::now();
    while !ready && !failed {
        while buf.len() >= 8 {
            let obj = u32::from_ne_bytes(buf[0..4].try_into().unwrap());
            let word = u32::from_ne_bytes(buf[4..8].try_into().unwrap());
            let size = (word >> 16) as usize;
            let op = (word & 0xffff) as u16;
            ensure!(size >= 8, "invalid Wayland message size");
            if buf.len() < size {
                break;
            }
            let body = buf[8..size].to_vec();
            buf.drain(..size);
            if obj == 1 && op == 0 {
                bail!("Wayland protocol error during screencopy");
            }
            if obj == 7 && op == 1 && body.len() >= 4 {
                flags = u32::from_ne_bytes(body[0..4].try_into().unwrap());
            } else if obj == 7 && op == 2 {
                ready = true;
            } else if obj == 7 && op == 3 {
                failed = true;
            }
        }
        if ready || failed {
            break;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(4),
            "screencopy timed out"
        );
        let n = stream.read(&mut tmp)?;
        ensure!(n > 0, "headless compositor disconnected during screencopy");
        buf.extend_from_slice(&tmp[..n]);
    }
    ensure!(ready && !failed, "screencopy frame failed");

    let mut file = fs::File::from(shm_fd);
    file.seek(SeekFrom::Start(0))?;
    let mut raw = Vec::with_capacity(byte_len);
    file.read_to_end(&mut raw)?;
    ensure!(raw.len() == byte_len, "short screencopy buffer");
    let rgba = shm_to_rgba(&raw, w, h, stride, flags & 1 != 0, fmt)?;
    let img = image::RgbaImage::from_raw(w, h, rgba).context("invalid screencopy image")?;
    let mut out = fs::File::create_new(path)?;
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(())
}

fn virtual_keyboard_key(mut stream: UnixStream, keycode: u32, mods: u32) -> Result<()> {
    let (globals, mut buf) = wl_globals(&mut stream)?;
    let &(seat_name, seat_ver) = globals
        .get("wl_seat")
        .context("nested compositor lacks wl_seat")?;
    let &(mgr_name, _) = globals
        .get("zwp_virtual_keyboard_manager_v1")
        .context("nested compositor lacks zwp_virtual_keyboard_manager_v1")?;

    let mut bind_seat = wl_u32s(&[seat_name]);
    bind_seat.extend_from_slice(&wl_str("wl_seat"));
    bind_seat.extend_from_slice(&wl_u32s(&[seat_ver.min(1), 4]));

    let mut bind_mgr = wl_u32s(&[mgr_name]);
    bind_mgr.extend_from_slice(&wl_str("zwp_virtual_keyboard_manager_v1"));
    bind_mgr.extend_from_slice(&wl_u32s(&[1, 5]));

    let mut init = Vec::new();
    init.extend_from_slice(&wl_msg(2, 0, &bind_seat)); // seat = 4
    init.extend_from_slice(&wl_msg(2, 0, &bind_mgr)); // mgr = 5
    init.extend_from_slice(&wl_msg(5, 0, &wl_u32s(&[4, 6]))); // create_virtual_keyboard(4, 6)
    stream.write_all(&init)?;

    let keymap_fd = create_memfd("rig-verify-keymap", XKB_US_KEYMAP)?;
    let keymap_msg = wl_msg(6, 0, &wl_u32s(&[1, XKB_US_KEYMAP.len() as u32]));
    wl_send_with_fd(&stream, &keymap_msg, &keymap_fd)?;

    let mut seq = Vec::new();
    if mods != 0 {
        seq.extend_from_slice(&wl_msg(6, 2, &wl_u32s(&[mods, 0, 0, 0])));
    }
    seq.extend_from_slice(&wl_msg(6, 1, &wl_u32s(&[1, keycode, 1]))); // key press
    seq.extend_from_slice(&wl_msg(6, 1, &wl_u32s(&[2, keycode, 0]))); // key release
    if mods != 0 {
        seq.extend_from_slice(&wl_msg(6, 2, &wl_u32s(&[0, 0, 0, 0])));
    }
    seq.extend_from_slice(&wl_msg(6, 3, &[])); // vkbd.destroy
    seq.extend_from_slice(&wl_msg(1, 0, &wl_u32s(&[7]))); // sync(7)
    stream.write_all(&seq)?;
    wl_wait_sync(&mut stream, &mut buf, 7, |_, _, _| {})?;
    Ok(())
}

fn resolve_click_target(
    node: &V,
    focused: &V,
    windows: &[V],
    outputs: &V,
) -> Result<(u32, u32, u32, u32)> {
    ensure!(node["occluded"] != true, "covered or stale target");
    ensure!(focused.is_object(), "no focused window");
    let focused_id = focused["id"]
        .as_u64()
        .context("missing focused window id")?;
    if let Some(want_id) = node["window"].as_u64() {
        ensure!(want_id == focused_id, "covered or stale target");
    } else if let Some(want_name) = node["window"].as_str() {
        let title_match = focused["title"].as_str() == Some(want_name);
        let app_match = focused["app_id"].as_str() == Some(want_name);
        ensure!(title_match || app_match, "covered or stale target");
    }
    if windows
        .iter()
        .any(|w| w["is_floating"] == true && w["id"].as_u64() != Some(focused_id))
    {
        bail!("covered or stale target");
    }

    let b = node["bounds"].as_array().context("missing bounds")?;
    let b = b
        .iter()
        .map(|n| n.as_f64().context("invalid geometry"))
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        b.len() == 4 && b.iter().all(|n| n.is_finite()) && b[2] > 0.0 && b[3] > 0.0,
        "invalid bounds"
    );

    let out_obj = outputs
        .as_object()
        .and_then(|m| m.values().next())
        .context("missing nested output")?;
    let logical = &out_obj["logical"];
    let out_w = logical["width"].as_f64().context("missing output width")?;
    let out_h = logical["height"]
        .as_f64()
        .context("missing output height")?;
    let out_scale = logical["scale"].as_f64().unwrap_or(1.0);
    ensure!(
        out_w > 0.0 && out_h > 0.0 && out_scale > 0.0,
        "invalid output geometry"
    );

    let div = if node["coordinate_space"].as_str() == Some("physical") {
        let s = node["scale"].as_f64().unwrap_or(out_scale);
        ensure!(s.is_finite() && s > 0.0, "invalid scale");
        s
    } else {
        1.0
    };
    let cx = (b[0] + b[2] / 2.0) / div;
    let cy = (b[1] + b[3] / 2.0) / div;

    let layout = &focused["layout"];
    let win_size = layout["window_size"]
        .as_array()
        .context("missing window_size")?;
    let ww = win_size
        .first()
        .and_then(V::as_f64)
        .context("invalid window width")?;
    let wh = win_size
        .get(1)
        .and_then(V::as_f64)
        .context("invalid window height")?;
    ensure!(
        cx >= 0.0 && cx < ww && cy >= 0.0 && cy < wh,
        "stale or clipped target bounds"
    );

    let (ox, oy) = if let Some(pos) = layout["tile_pos_in_workspace_view"].as_array() {
        (
            pos.first().and_then(V::as_f64).unwrap_or(0.0),
            pos.get(1).and_then(V::as_f64).unwrap_or(0.0),
        )
    } else if layout["pos_in_scrolling_layout"] == json!([1, 1]) {
        (0.0, 0.0)
    } else {
        bail!("cannot resolve non-origin tiled window position");
    };
    let (dx, dy) = if let Some(off) = layout["window_offset_in_tile"].as_array() {
        (
            off.first().and_then(V::as_f64).unwrap_or(0.0),
            off.get(1).and_then(V::as_f64).unwrap_or(0.0),
        )
    } else {
        (0.0, 0.0)
    };

    let gx = ox + dx + cx;
    let gy = oy + dy + cy;
    ensure!(
        gx >= 0.0 && gx < out_w && gy >= 0.0 && gy < out_h,
        "offscreen"
    );

    Ok((
        (gx * 1000.0).round() as u32,
        (gy * 1000.0).round() as u32,
        (out_w * 1000.0).round() as u32,
        (out_h * 1000.0).round() as u32,
    ))
}

impl Nested {
    pub fn new(dir: &Path) -> Result<Self> {
        let parent = parent_display()?;
        let runtime = dir.join("wl");
        private(&runtime)?;
        let config = runtime.join("config.kdl");
        fs::write(
            &config,
            concat!(
                "xwayland-satellite { off; }\n",
                "animations { off; }\n",
                "hotkey-overlay { skip-at-startup; }\n",
                "layout {\n",
                "    gaps 0\n",
                "    default-column-width { proportion 1.0; }\n",
                "    border { off; }\n",
                "    focus-ring { off; }\n",
                "}\n",
            ),
        )?;
        let log = runtime.join("log");
        let mut cmd = Command::new("niri");
        cmd.env_clear()
            .env("PATH", env::var_os("PATH").unwrap_or_default())
            .env("HOME", &runtime)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("WAYLAND_DISPLAY", parent)
            .arg("--config")
            .arg(config)
            .stdout(Stdio::null())
            .stderr(fs::File::create_new(&log)?);
        let mut n = Self {
            child: owned(&mut cmd).context("launch nested niri")?,
            display: PathBuf::new(),
            ipc: PathBuf::new(),
        };
        let start = Instant::now();
        loop {
            ensure!(!stopped(), "interrupted");
            ensure!(
                n.child.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(5),
                "nested niri startup failed: {}",
                fs::read_to_string(&log).unwrap_or_default()
            );
            for e in fs::read_dir(&runtime)? {
                let e = e?;
                if !e.file_type()?.is_socket() {
                    continue;
                }
                let name = e.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("wayland-") {
                    n.display = e.path()
                }
                if name.starts_with("niri.") && name.ends_with(".sock") {
                    n.ipc = e.path()
                }
            }
            if !n.display.as_os_str().is_empty() && !n.ipc.as_os_str().is_empty() {
                n.verify()?;
                n.windows()?;
                return Ok(n);
            }
            sleep(Duration::from_millis(40));
        }
    }
    fn connect(&self, path: &Path) -> Result<UnixStream> {
        let s = UnixStream::connect(path)?;
        ensure!(peer(&s)? == self.child.id(), "wrong nested compositor");
        Ok(s)
    }
    fn ipc(&self, msg: V) -> Result<V> {
        request(self.connect(&self.ipc)?, msg)
    }
    fn windows(&self) -> Result<V> {
        let reply = self.ipc(json!("Windows"))?;
        ensure!(reply["Windows"].is_array(), "invalid niri Windows reply");
        Ok(reply)
    }
    fn outputs(&self) -> Result<V> {
        let reply = self.ipc(json!("Outputs"))?;
        ensure!(reply["Outputs"].is_object(), "invalid niri Outputs reply");
        Ok(reply)
    }
    fn focused_window(&self) -> Result<V> {
        let reply = self.ipc(json!("FocusedWindow"))?;
        ensure!(
            reply.get("FocusedWindow").is_some(),
            "invalid niri FocusedWindow reply"
        );
        Ok(reply["FocusedWindow"].clone())
    }
    pub fn output_info(&self) -> Result<V> {
        let outputs = self.outputs()?["Outputs"].clone();
        let out = outputs
            .as_object()
            .and_then(|m| m.values().next())
            .cloned()
            .unwrap_or(V::Null);
        Ok(json!({
            "name": out["name"],
            "logical": out["logical"],
            "compositor": "niri",
            "mode": "nested-winit",
            "headless_supported": false
        }))
    }
    pub fn probe(&mut self, dir: &Path, v: &mut V) -> Result<()> {
        let mut cmd = Command::new("timeout");
        self.bind(&mut cmd);
        let out = cmd
            .env("XDG_RUNTIME_DIR", dir)
            .args(["4", "wayland-info"])
            .output()?;
        let globals = String::from_utf8_lossy(&out.stdout);
        ensure!(
            out.status.success()
                && globals.contains("xdg_wm_base")
                && globals.contains("wl_output"),
            "nested wayland-info failed, check wayland-utils and output availability"
        );
        let has_vptr = globals.contains("zwlr_virtual_pointer_manager_v1");
        let has_vkbd = globals.contains("zwp_virtual_keyboard_manager_v1");
        v["input"] = json!(match (has_vptr, has_vkbd) {
            (true, true) =>
                "zwlr_virtual_pointer_v1 + zwp_virtual_keyboard_manager_v1 (private nested niri)",
            (true, false) => "zwlr_virtual_pointer_v1 (private nested niri)",
            _ => "physical click unsupported",
        });
        let version = self.ipc(json!("Version"))?;
        v["niri_version"] = version["Version"].clone();
        v["niri_ipc"] = json!("verified");
        v["output"] = self.output_info()?;
        self.capture(&dir.join("probe.png"))?;
        v["nested_capture"] = json!("decoded PNG");
        Ok(())
    }
}

impl Display for Nested {
    fn bind(&self, c: &mut Command) {
        bind_client(c, &self.display)
    }
    fn check(&mut self) -> Result<()> {
        ensure!(self.child.try_wait()?.is_none(), "nested niri exited");
        Ok(())
    }
    fn verify(&mut self) -> Result<()> {
        self.check()?;
        self.connect(&self.display)?;
        Ok(())
    }
    fn visible(&self) -> Result<bool> {
        Ok(!self.windows()?["Windows"].as_array().unwrap().is_empty())
    }
    fn click(&mut self, node: &V) -> Result<()> {
        self.verify()?;
        let focused = self.focused_window()?;
        let windows = self.windows()?;
        let outputs = self.outputs()?;
        let (x, y, x_ext, y_ext) = resolve_click_target(
            node,
            &focused,
            windows["Windows"].as_array().unwrap(),
            &outputs["Outputs"],
        )?;
        virtual_pointer_click(self.connect(&self.display)?, x, y, x_ext, y_ext)
    }
    fn key(&mut self, spec: &str) -> Result<()> {
        self.verify()?;
        let focused = self.focused_window()?;
        ensure!(focused.is_object(), "no focused window");
        let (keycode, mods) = parse_key_spec(spec)?;
        virtual_keyboard_key(self.connect(&self.display)?, keycode, mods)
    }
    fn capture(&mut self, path: &Path) -> Result<()> {
        self.verify()?;
        // Never allow an output path to be interpreted as a strftime template.
        let tmp = self.display.with_file_name(format!("{}.png", random()?));
        self.ipc(json!({"Action":{"ScreenshotScreen":{"write_to_disk":true,"show_pointer":false,"path":tmp}}}))?;
        let t = Instant::now();
        loop {
            self.check()?;
            if let Ok(bytes) = fs::read(&tmp)
                && image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).is_ok()
            {
                fs::File::create_new(path)?.write_all(&bytes)?;
                fs::remove_file(tmp)?;
                return Ok(());
            }
            ensure!(
                t.elapsed() < Duration::from_secs(4),
                "nested screenshot did not produce a valid PNG"
            );
            sleep(Duration::from_millis(40));
        }
    }
}

struct VirtualInput {
    stream: UnixStream,
    buf: Vec<u8>,
    next_id: u32,
    time_ms: u32,
    has_vptr: bool,
    has_vkbd: bool,
}

impl VirtualInput {
    fn new(mut stream: UnixStream) -> Result<Self> {
        let (globals, mut buf) = wl_globals(&mut stream)?;
        let mut init = Vec::new();
        let mut has_vptr = false;
        let mut has_vkbd = false;
        let mut seat_bound = false;

        if let Some(&(seat_name, seat_ver)) = globals.get("wl_seat") {
            let mut b = wl_u32s(&[seat_name]);
            b.extend_from_slice(&wl_str("wl_seat"));
            b.extend_from_slice(&wl_u32s(&[seat_ver.min(1), 4]));
            init.extend_from_slice(&wl_msg(2, 0, &b)); // wl_seat = 4
            seat_bound = true;
        }
        if let Some(&(mgr_name, mgr_ver)) = globals.get("zwlr_virtual_pointer_manager_v1") {
            let mut b = wl_u32s(&[mgr_name]);
            b.extend_from_slice(&wl_str("zwlr_virtual_pointer_manager_v1"));
            b.extend_from_slice(&wl_u32s(&[mgr_ver.min(2), 5]));
            init.extend_from_slice(&wl_msg(2, 0, &b)); // vptr_mgr = 5
            init.extend_from_slice(&wl_msg(5, 0, &wl_u32s(&[0, 6]))); // vptr = 6
            has_vptr = true;
        }
        if seat_bound && let Some(&(mgr_name, _)) = globals.get("zwp_virtual_keyboard_manager_v1") {
            let mut b = wl_u32s(&[mgr_name]);
            b.extend_from_slice(&wl_str("zwp_virtual_keyboard_manager_v1"));
            b.extend_from_slice(&wl_u32s(&[1, 7]));
            init.extend_from_slice(&wl_msg(2, 0, &b)); // vkbd_mgr = 7
            init.extend_from_slice(&wl_msg(7, 0, &wl_u32s(&[4, 8]))); // vkbd = 8
            has_vkbd = true;
        }
        stream.write_all(&init)?;
        if has_vkbd {
            let keymap_fd = create_memfd("rig-verify-keymap", XKB_US_KEYMAP)?;
            let keymap_msg = wl_msg(8, 0, &wl_u32s(&[1, XKB_US_KEYMAP.len() as u32]));
            wl_send_with_fd(&stream, &keymap_msg, &keymap_fd)?;
        }
        stream.write_all(&wl_msg(1, 0, &wl_u32s(&[9])))?; // sync(9)
        wl_wait_sync(&mut stream, &mut buf, 9, |_, _, _| {})?;
        Ok(Self {
            stream,
            buf,
            next_id: 10,
            time_ms: 10,
            has_vptr,
            has_vkbd,
        })
    }
    fn sync(&mut self) -> Result<()> {
        let id = self.next_id;
        self.next_id += 1;
        self.stream.write_all(&wl_msg(1, 0, &wl_u32s(&[id])))?;
        wl_wait_sync(&mut self.stream, &mut self.buf, id, |_, _, _| {})
    }
    fn click(&mut self, x: u32, y: u32, x_ext: u32, y_ext: u32) -> Result<()> {
        ensure!(
            self.has_vptr,
            "headless compositor lacks zwlr_virtual_pointer_manager_v1"
        );
        self.time_ms += 10;
        let t0 = self.time_ms;
        let mut m = wl_msg(6, 1, &wl_u32s(&[t0, x, y, x_ext, y_ext]));
        m.extend_from_slice(&wl_msg(6, 4, &[]));
        self.stream.write_all(&m)?;
        self.sync()?;
        self.time_ms += 10;
        let t1 = self.time_ms;
        let mut p = wl_msg(6, 2, &wl_u32s(&[t1, BTN_LEFT, 1]));
        p.extend_from_slice(&wl_msg(6, 4, &[]));
        self.stream.write_all(&p)?;
        self.sync()?;
        self.time_ms += 10;
        let t2 = self.time_ms;
        let mut r = wl_msg(6, 2, &wl_u32s(&[t2, BTN_LEFT, 0]));
        r.extend_from_slice(&wl_msg(6, 4, &[]));
        self.stream.write_all(&r)?;
        self.sync()
    }
    fn key(&mut self, keycode: u32, mods: u32) -> Result<()> {
        ensure!(
            self.has_vkbd,
            "headless compositor lacks zwp_virtual_keyboard_manager_v1"
        );
        let mut seq = Vec::new();
        if mods != 0 {
            seq.extend_from_slice(&wl_msg(8, 2, &wl_u32s(&[mods, 0, 0, 0])));
        }
        self.time_ms += 10;
        seq.extend_from_slice(&wl_msg(8, 1, &wl_u32s(&[self.time_ms, keycode, 1])));
        self.time_ms += 10;
        seq.extend_from_slice(&wl_msg(8, 1, &wl_u32s(&[self.time_ms, keycode, 0])));
        if mods != 0 {
            seq.extend_from_slice(&wl_msg(8, 2, &wl_u32s(&[0, 0, 0, 0])));
        }
        self.stream.write_all(&seq)?;
        self.sync()
    }
}

pub struct Headless {
    child: Child,
    display: PathBuf,
    input: Option<VirtualInput>,
}

impl Drop for Headless {
    fn drop(&mut self) {
        let _ = self.input.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Headless {
    pub fn new(dir: &Path) -> Result<Self> {
        let runtime = dir.join("wl");
        private(&runtime)?;
        let cfg_dir = runtime.join("labwc");
        fs::create_dir(&cfg_dir)?;
        fs::write(
            cfg_dir.join("rc.xml"),
            concat!(
                "<?xml version=\"1.0\"?>\n",
                "<labwc_config>\n",
                "  <windowRules>\n",
                "    <windowRule identifier=\"*\" serverDecoration=\"no\">\n",
                "      <action name=\"MoveTo\" x=\"0\" y=\"0\"/>\n",
                "    </windowRule>\n",
                "  </windowRules>\n",
                "</labwc_config>\n",
            ),
        )?;
        let log = runtime.join("log");
        let mut cmd = Command::new("labwc");
        cmd.env_clear()
            .env("PATH", env::var_os("PATH").unwrap_or_default())
            .env("HOME", &runtime)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("XDG_CONFIG_HOME", &runtime)
            .env("WLR_BACKENDS", "headless")
            .env("WLR_LIBINPUT_NO_DEVICES", "1")
            .env("WLR_HEADLESS_OUTPUTS", "1")
            .arg("-C")
            .arg(&cfg_dir)
            .stdout(Stdio::null())
            .stderr(fs::File::create_new(&log)?);
        let mut h = Self {
            child: owned(&mut cmd).context("launch headless labwc (install labwc)")?,
            display: PathBuf::new(),
            input: None,
        };
        let start = Instant::now();
        loop {
            ensure!(!stopped(), "interrupted");
            ensure!(
                h.child.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(5),
                "headless labwc startup failed: {}",
                fs::read_to_string(&log).unwrap_or_default()
            );
            for e in fs::read_dir(&runtime)? {
                let e = e?;
                if !e.file_type()?.is_socket() {
                    continue;
                }
                let name = e.file_name();
                if name.to_string_lossy().starts_with("wayland-") {
                    h.display = e.path();
                    break;
                }
            }
            if !h.display.as_os_str().is_empty() {
                h.verify()?;
                let _ = wl_output_mode(h.connect(&h.display)?)?;
                h.input = Some(VirtualInput::new(h.connect(&h.display)?)?);
                return Ok(h);
            }
            sleep(Duration::from_millis(40));
        }
    }
    fn connect(&self, path: &Path) -> Result<UnixStream> {
        let s = UnixStream::connect(path)?;
        ensure!(peer(&s)? == self.child.id(), "wrong headless compositor");
        Ok(s)
    }
    pub fn output_info(&self) -> Result<V> {
        let (w, h, scale) = wl_output_mode(self.connect(&self.display)?)?;
        Ok(json!({
            "name": "HEADLESS-1",
            "logical": {"x": 0, "y": 0, "width": w, "height": h, "scale": scale},
            "compositor": "labwc",
            "mode": "headless-wlroots",
            "headless_supported": true
        }))
    }
    pub fn probe(&mut self, dir: &Path, v: &mut V) -> Result<()> {
        let (globals, _) = wl_globals(&mut self.connect(&self.display)?)?;
        ensure!(
            globals.contains_key("xdg_wm_base")
                && globals.contains_key("wl_output")
                && globals.contains_key("zwlr_screencopy_manager_v1"),
            "headless compositor lacks required Wayland protocols"
        );
        let has_vptr = globals.contains_key("zwlr_virtual_pointer_manager_v1");
        let has_vkbd = globals.contains_key("zwp_virtual_keyboard_manager_v1");
        v["input"] = json!(match (has_vptr, has_vkbd) {
            (true, true) => "zwlr_virtual_pointer_v1 + zwp_virtual_keyboard_v1 (headless labwc)",
            (true, false) => "zwlr_virtual_pointer_v1 (headless labwc)",
            _ => "physical click unsupported",
        });
        v["output"] = self.output_info()?;
        self.capture(&dir.join("probe.png"))?;
        v["headless_capture"] = json!("decoded PNG");
        Ok(())
    }
}

impl Display for Headless {
    fn bind(&self, c: &mut Command) {
        bind_client(c, &self.display)
    }
    fn check(&mut self) -> Result<()> {
        ensure!(self.child.try_wait()?.is_none(), "headless labwc exited");
        Ok(())
    }
    fn verify(&mut self) -> Result<()> {
        self.check()?;
        self.connect(&self.display)?;
        Ok(())
    }
    fn visible(&self) -> Result<bool> {
        wl_has_toplevel(self.connect(&self.display)?)
    }
    fn click(&mut self, node: &V) -> Result<()> {
        self.verify()?;
        ensure!(node["occluded"] != true, "covered or stale target");
        ensure!(self.visible()?, "no mapped window");
        let b = node["bounds"].as_array().context("missing bounds")?;
        let b = b
            .iter()
            .map(|n| n.as_f64().context("invalid geometry"))
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            b.len() == 4 && b.iter().all(|n| n.is_finite()) && b[2] > 0.0 && b[3] > 0.0,
            "invalid bounds"
        );
        let (out_w, out_h, out_scale) = wl_output_mode(self.connect(&self.display)?)?;
        let div = if node["coordinate_space"].as_str() == Some("physical") {
            let s = node["scale"].as_f64().unwrap_or(out_scale);
            ensure!(s.is_finite() && s > 0.0, "invalid scale");
            s
        } else {
            1.0
        };
        let cx = (b[0] + b[2] / 2.0) / div;
        let cy = (b[1] + b[3] / 2.0) / div;
        ensure!(
            cx >= 0.0 && cx < f64::from(out_w) && cy >= 0.0 && cy < f64::from(out_h),
            "offscreen"
        );
        self.input.as_mut().context("no virtual input")?.click(
            (cx * 1000.0).round() as u32,
            (cy * 1000.0).round() as u32,
            out_w * 1000,
            out_h * 1000,
        )
    }
    fn key(&mut self, spec: &str) -> Result<()> {
        self.verify()?;
        ensure!(self.visible()?, "no mapped window");
        let (keycode, mods) = parse_key_spec(spec)?;
        self.input
            .as_mut()
            .context("no virtual input")?
            .key(keycode, mods)
    }
    fn capture(&mut self, path: &Path) -> Result<()> {
        self.verify()?;
        wl_screencopy_png(self.connect(&self.display)?, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn client_routes_only_to_nested_display() {
        let mut cmd = Command::new("/usr/bin/env");
        cmd.env_clear();
        for key in [
            "DISPLAY",
            "NIRI_SOCKET",
            "WAYLAND_DISPLAY",
            "WAYLAND_SOCKET",
            "XAUTHORITY",
            "DBUS_SESSION_BUS_ADDRESS",
        ] {
            cmd.env(key, "outer");
        }
        bind_client(&mut cmd, Path::new("/private/wayland-1"));
        let output = cmd.output().unwrap();
        let vars = String::from_utf8_lossy(&output.stdout);
        assert!(
            vars.lines()
                .any(|s| s == "WAYLAND_DISPLAY=/private/wayland-1")
        );
        assert!(vars.lines().any(|s| s == "GDK_BACKEND=wayland"));
        assert!(!vars.lines().any(|s| s.ends_with("=outer")));
    }

    #[test]
    fn ipc_frames_and_errors() {
        for reply in [
            json!({"Ok":{"Windows":[{"id":42}]}}),
            json!({"Err":"denied"}),
            json!({}),
        ] {
            let mut sent = Vec::new();
            let response = exchange(&mut sent, format!("{reply}\n").as_bytes(), json!("Windows"));
            assert_eq!(sent, b"\"Windows\"\n");
            if reply.get("Ok").is_some() {
                assert_eq!(response.unwrap()["Windows"][0]["id"], 42)
            } else {
                assert!(response.is_err())
            }
        }
    }

    #[test]
    fn click_target_resolution_and_rejection() {
        let focused = json!({
            "id": 7,
            "title": "Counter",
            "app_id": "rig.demo",
            "is_floating": false,
            "layout": {
                "pos_in_scrolling_layout": [1, 1],
                "window_size": [600, 400],
                "tile_pos_in_workspace_view": null,
                "window_offset_in_tile": [10.0, 20.0]
            }
        });
        let outputs = json!({
            "winit": {
                "logical": { "width": 1200, "height": 800, "scale": 1.5 }
            }
        });
        let node = json!({
            "window": "rig.demo",
            "bounds": [100, 50, 80, 40],
            "occluded": false
        });
        // center = (140, 70) + offset (10, 20) = (150, 90)
        assert_eq!(
            resolve_click_target(&node, &focused, std::slice::from_ref(&focused), &outputs)
                .unwrap(),
            (150_000, 90_000, 1_200_000, 800_000)
        );

        // Physical scale conversion
        let phys = json!({
            "bounds": [150, 75, 120, 60],
            "coordinate_space": "physical",
            "scale": 1.5
        });
        assert_eq!(
            resolve_click_target(&phys, &focused, std::slice::from_ref(&focused), &outputs)
                .unwrap(),
            (150_000, 90_000, 1_200_000, 800_000)
        );

        // Occluded node rejected
        let occluded = json!({ "bounds": [100, 50, 80, 40], "occluded": true });
        assert!(
            resolve_click_target(
                &occluded,
                &focused,
                std::slice::from_ref(&focused),
                &outputs
            )
            .is_err()
        );

        // Floating window covering focused window rejected
        let floating = json!({ "id": 99, "is_floating": true });
        assert!(
            resolve_click_target(&node, &focused, &[focused.clone(), floating], &outputs).is_err()
        );

        // Stale window id rejected
        let stale = json!({ "window": 999, "bounds": [100, 50, 80, 40] });
        assert!(
            resolve_click_target(&stale, &focused, std::slice::from_ref(&focused), &outputs)
                .is_err()
        );

        // Out-of-window bounds rejected
        let clipped = json!({ "bounds": [700, 50, 80, 40] });
        assert!(
            resolve_click_target(&clipped, &focused, std::slice::from_ref(&focused), &outputs)
                .is_err()
        );
    }

    #[test]
    fn key_spec_parsing() {
        assert_eq!(parse_key_spec("Return").unwrap(), (28, 0));
        assert_eq!(parse_key_spec("space").unwrap(), (57, 0));
        assert_eq!(parse_key_spec("a").unwrap(), (30, 0));
        assert_eq!(parse_key_spec("A").unwrap(), (30, 1));
        assert_eq!(parse_key_spec("Ctrl+a").unwrap(), (30, 4));
        assert_eq!(parse_key_spec("Ctrl+Shift+Tab").unwrap(), (15, 5));
        assert!(parse_key_spec("Bogus+a").is_err());
        assert!(parse_key_spec("NotAKey").is_err());
    }

    #[test]
    fn shm_conversion_handles_formats_and_inversion() {
        // 2x2 image: top row [255,0,0,0], bottom row [0,255,0,128]
        let src = [255, 0, 0, 0, 255, 0, 0, 0, 0, 255, 0, 128, 0, 255, 0, 128];
        let xrgb = shm_to_rgba(&src, 2, 2, 8, false, SHM_XRGB8888).unwrap();
        assert_eq!(&xrgb[0..4], &[0, 0, 255, 255]);
        assert_eq!(&xrgb[8..12], &[0, 255, 0, 255]);
        let argb_inv = shm_to_rgba(&src, 2, 2, 8, true, SHM_ARGB8888).unwrap();
        assert_eq!(&argb_inv[0..4], &[0, 255, 0, 128]);
        assert_eq!(&argb_inv[8..12], &[0, 0, 255, 0]);
        let xbgr = shm_to_rgba(&src, 2, 2, 8, false, SHM_XBGR8888).unwrap();
        assert_eq!(&xbgr[0..4], &[255, 0, 0, 255]);
    }
}
