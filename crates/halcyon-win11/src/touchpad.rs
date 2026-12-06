//! Windows 11 Precision Touchpad multi-finger gesture recognizer (Raw Input `WM_INPUT` HID digitizer).

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Recognized Precision Touchpad multi-finger gesture routed to Halcyon drawers and workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TouchpadGesture {
    ThreeFingerTap,
    FourFingerTap,
    ThreeFingerSwipeHorizontal { delta: f32 },
    ThreeFingerSwipeUp,
    ThreeFingerSwipeDown,
    FourFingerSwipeDown,
}

/// Normalized single touchpad contact sample fed into `TouchpadGestureRecognizer`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchpadContactFrame {
    /// Active simultaneous finger count (`0..=5`).
    pub contact_count: u8,
    /// Normalized centroid X in `[0.0, 1.0]`.
    pub centroid_x: f32,
    /// Normalized centroid Y in `[0.0, 1.0]`.
    pub centroid_y: f32,
}

/// Pure state-machine recognizer for 3-finger & 4-finger taps and directional swipes.
#[derive(Debug, Clone)]
pub struct TouchpadGestureRecognizer {
    active_since: Option<Instant>,
    max_contacts: u8,
    start_x: f32,
    start_y: f32,
    last_x: f32,
    last_y: f32,
    has_anchor: bool,
    emitted_swipe: bool,
}

impl Default for TouchpadGestureRecognizer {
    fn default() -> Self {
        Self::new()
    }
}

impl TouchpadGestureRecognizer {
    /// Creates a new idle touchpad gesture recognizer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active_since: None,
            max_contacts: 0,
            start_x: 0.0,
            start_y: 0.0,
            last_x: 0.0,
            last_y: 0.0,
            has_anchor: false,
            emitted_swipe: false,
        }
    }

    /// Feeds one contact frame into the state machine and emits a gesture when thresholds trigger.
    pub fn push_frame(
        &mut self,
        frame: TouchpadContactFrame,
        now: Instant,
    ) -> Option<TouchpadGesture> {
        if frame.contact_count == 0 {
            let gesture = self.finalize_on_lift(now);
            self.reset();
            return gesture;
        }

        if self.active_since.is_none() {
            self.active_since = Some(now);
        }

        if frame.contact_count > self.max_contacts {
            self.max_contacts = frame.contact_count;
            if frame.contact_count >= 3 && !self.has_anchor {
                self.start_x = frame.centroid_x;
                self.start_y = frame.centroid_y;
                self.has_anchor = true;
            }
        }

        self.last_x = frame.centroid_x;
        self.last_y = frame.centroid_y;

        if self.has_anchor && !self.emitted_swipe && self.max_contacts >= 3 {
            let dx = self.last_x - self.start_x;
            let dy = self.last_y - self.start_y;
            let adx = dx.abs();
            let ady = dy.abs();

            if self.max_contacts == 3 && adx >= 0.11 && adx > ady * 1.35 {
                self.emitted_swipe = true;
                return Some(TouchpadGesture::ThreeFingerSwipeHorizontal { delta: dx });
            }
            if self.max_contacts == 3 && dy <= -0.11 && ady > adx * 1.35 {
                self.emitted_swipe = true;
                return Some(TouchpadGesture::ThreeFingerSwipeUp);
            }
            if self.max_contacts == 3 && dy >= 0.11 && ady > adx * 1.35 {
                self.emitted_swipe = true;
                return Some(TouchpadGesture::ThreeFingerSwipeDown);
            }
            if self.max_contacts >= 4 && dy >= 0.10 && ady > adx * 1.25 {
                self.emitted_swipe = true;
                return Some(TouchpadGesture::FourFingerSwipeDown);
            }
        }

        None
    }

    fn finalize_on_lift(&self, now: Instant) -> Option<TouchpadGesture> {
        if self.emitted_swipe {
            return None;
        }
        let started = self.active_since?;
        let elapsed = now.saturating_duration_since(started);
        let dx = (self.last_x - self.start_x).abs();
        let dy = (self.last_y - self.start_y).abs();
        let travel = (dx * dx + dy * dy).sqrt();

        if elapsed <= Duration::from_millis(260) && travel < 0.045 {
            return match self.max_contacts {
                3 => Some(TouchpadGesture::ThreeFingerTap),
                4 => Some(TouchpadGesture::FourFingerTap),
                _ => None,
            };
        }
        None
    }

    fn reset(&mut self) {
        self.active_since = None;
        self.max_contacts = 0;
        self.has_anchor = false;
        self.emitted_swipe = false;
    }
}

/// Registers a background-capable Precision Touchpad HID digitizer (`0x0D` / `0x05`) Raw Input sink.
#[cfg(windows)]
pub(crate) fn register_touchpad_raw_input(hwnd: windows_sys::Win32::Foundation::HWND) -> bool {
    use std::mem::size_of;
    use windows_sys::Win32::UI::Input::{RegisterRawInputDevices, RAWINPUTDEVICE, RIDEV_INPUTSINK};

    let device = RAWINPUTDEVICE {
        usUsagePage: 0x0D, // HID_USAGE_PAGE_DIGITIZER
        usUsage: 0x05,     // HID_USAGE_DIGITIZER_TOUCH_PAD
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };

    // SAFETY: Passes a single valid `RAWINPUTDEVICE` struct with exact byte size to Win32.
    unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
}

/// Parses a Win32 `WM_INPUT` `HRAWINPUT` digitizer report into `TouchpadGestureRecognizer`.
#[cfg(windows)]
pub(crate) fn process_wm_input(
    lparam: windows_sys::Win32::Foundation::LPARAM,
    recognizer: &mut TouchpadGestureRecognizer,
) -> Option<TouchpadGesture> {
    use std::mem::size_of;
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEHID,
    };

    let hraw = lparam as HRAWINPUT;
    let mut size: u32 = 0;
    let header_size = size_of::<RAWINPUTHEADER>() as u32;

    // SAFETY: Queries required buffer byte size for the current `WM_INPUT` handle.
    let res = unsafe { GetRawInputData(hraw, RID_INPUT, null_mut(), &mut size, header_size) };
    if res == u32::MAX || size < header_size || size > 4096 {
        return None;
    }

    let mut buffer = vec![0u8; size as usize];
    // SAFETY: Reads raw input packet into our properly sized stack-owned `Vec<u8>`.
    let read = unsafe {
        GetRawInputData(
            hraw,
            RID_INPUT,
            buffer.as_mut_ptr().cast(),
            &mut size,
            header_size,
        )
    };
    if read == u32::MAX || (read as usize) < size_of::<RAWINPUTHEADER>() {
        return None;
    }

    // SAFETY: `buffer` is at least `size_of::<RAWINPUTHEADER>()` bytes; inspect `dwType` first.
    let header = unsafe { &*(buffer.as_ptr().cast::<RAWINPUTHEADER>()) };
    if header.dwType != RIM_TYPEHID {
        return None;
    }
    if (read as usize) < size_of::<RAWINPUT>() {
        return None;
    }

    // SAFETY: Validated `RIM_TYPEHID` and buffer length >= `size_of::<RAWINPUT>()`, so `.hid` union field is active.
    let (hid_count, hid_size) = unsafe {
        let raw = &*(buffer.as_ptr().cast::<RAWINPUT>());
        (
            raw.data.hid.dwCount as usize,
            raw.data.hid.dwSizeHid as usize,
        )
    };
    if hid_count == 0 || hid_size < 6 {
        return None;
    }

    let payload_offset = size_of::<RAWINPUTHEADER>() + 8;
    if payload_offset + hid_size > buffer.len() {
        return None;
    }
    let report = &buffer[payload_offset..payload_offset + hid_size];
    let frame = parse_ptp_hid_report_heuristic(report)?;
    recognizer.push_frame(frame, Instant::now())
}

/// Extracts contact count and normalized centroid from standard Microsoft Precision Touchpad
/// parallel/hybrid HID reports (`[report_id, flags, x_lo, x_hi, y_lo, y_hi, ..., contact_count]`).
#[must_use]
pub fn parse_ptp_hid_report_heuristic(report: &[u8]) -> Option<TouchpadContactFrame> {
    if report.len() < 7 {
        return None;
    }
    // In Microsoft's Precision Touchpad HID specification, contact count sits in the trailing
    // summary byte (or byte 1 low nibble on single-contact packets) in range `0..=5`.
    let trailing_count = *report.last()?;
    let tip_active = (report[1] & 0x01) != 0;
    let contact_count = if trailing_count <= 5 {
        trailing_count
    } else if tip_active {
        1
    } else {
        0
    };

    let raw_x = u16::from_le_bytes([report[2], report[3]]);
    let raw_y = u16::from_le_bytes([report[4], report[5]]);
    let centroid_x = (f32::from(raw_x) / 4096.0).clamp(0.0, 1.0);
    let centroid_y = (f32::from(raw_y) / 4096.0).clamp(0.0, 1.0);

    Some(TouchpadContactFrame {
        contact_count,
        centroid_x,
        centroid_y,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_three_finger_tap_and_four_finger_swipe_down() {
        let mut rec = TouchpadGestureRecognizer::new();
        let t0 = Instant::now();

        assert_eq!(
            rec.push_frame(
                TouchpadContactFrame {
                    contact_count: 3,
                    centroid_x: 0.5,
                    centroid_y: 0.5,
                },
                t0,
            ),
            None
        );
        assert_eq!(
            rec.push_frame(
                TouchpadContactFrame {
                    contact_count: 0,
                    centroid_x: 0.505,
                    centroid_y: 0.505,
                },
                t0 + Duration::from_millis(90),
            ),
            Some(TouchpadGesture::ThreeFingerTap)
        );

        assert_eq!(
            rec.push_frame(
                TouchpadContactFrame {
                    contact_count: 4,
                    centroid_x: 0.5,
                    centroid_y: 0.2,
                },
                t0 + Duration::from_secs(1),
            ),
            None
        );
        assert_eq!(
            rec.push_frame(
                TouchpadContactFrame {
                    contact_count: 4,
                    centroid_x: 0.51,
                    centroid_y: 0.36,
                },
                t0 + Duration::from_millis(1120),
            ),
            Some(TouchpadGesture::FourFingerSwipeDown)
        );
    }

    #[test]
    fn recognizes_three_finger_horizontal_workspace_swipe() {
        let mut rec = TouchpadGestureRecognizer::new();
        let t0 = Instant::now();
        rec.push_frame(
            TouchpadContactFrame {
                contact_count: 3,
                centroid_x: 0.3,
                centroid_y: 0.5,
            },
            t0,
        );
        let gesture = rec.push_frame(
            TouchpadContactFrame {
                contact_count: 3,
                centroid_x: 0.52,
                centroid_y: 0.51,
            },
            t0 + Duration::from_millis(60),
        );
        assert!(matches!(
            gesture,
            Some(TouchpadGesture::ThreeFingerSwipeHorizontal { delta }) if delta > 0.15
        ));
    }
}
