use std::io;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_LEFT,
    VK_LWIN, VK_RIGHT,
};

pub fn switch_by_delta(delta: isize) -> io::Result<()> {
    if delta == 0 {
        return Ok(());
    }
    let direction = if delta > 0 { VK_RIGHT } else { VK_LEFT };
    let mut inputs = vec![input(VK_LWIN, false), input(VK_CONTROL, false)];
    for _ in 0..delta.unsigned_abs() {
        inputs.push(input(direction, false));
        inputs.push(input(direction, true));
    }
    inputs.push(input(VK_CONTROL, true));
    inputs.push(input(VK_LWIN, true));
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
fn input(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY, release: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: if release {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
