//! Presses through the compositor's virtual pointer: `clicker X Y COUNT INTERVAL_MS`, X and Y
//! as fractions of the screen.

use std::time::Duration;

use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{wl_pointer, wl_registry, wl_seat},
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

#[derive(Default)]
struct S {
    manager: Option<ZwlrVirtualPointerManagerV1>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for S {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, .. } = e
            && interface == "zwlr_virtual_pointer_manager_v1"
        {
            s.manager = Some(r.bind(name, 1, qh, ()));
        }
    }
}
delegate_noop!(S: ignore ZwlrVirtualPointerManagerV1);
delegate_noop!(S: ignore ZwlrVirtualPointerV1);
delegate_noop!(S: ignore wl_seat::WlSeat);

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (x, y, n, gap): (f64, f64, u32, u64) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let conn = Connection::connect_to_env().unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut s = S::default();
    q.roundtrip(&mut s).unwrap();
    let vp = s.manager.as_ref().expect("no virtual pointer").create_virtual_pointer(None, &qh, ());
    let ext = 10_000u32;
    let t = || (menu_latency::now_us() / 1000) as u32;
    vp.motion_absolute(t(), (x * ext as f64) as u32, (y * ext as f64) as u32, ext, ext);
    vp.frame();
    conn.flush().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    for _ in 0..n {
        vp.button(t(), 0x110, wl_pointer::ButtonState::Pressed);
        vp.frame();
        conn.flush().unwrap();
        std::thread::sleep(Duration::from_millis(30));
        vp.button(t(), 0x110, wl_pointer::ButtonState::Released);
        vp.frame();
        conn.flush().unwrap();
        std::thread::sleep(Duration::from_millis(gap));
    }
}
