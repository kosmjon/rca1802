//! Two-level port expander: one group-select port and two data ports reach many
//! devices (requirement 5).
//!
//! `OUT select_port` latches a group byte and `INP select_port` reads it back.
//! `port_a` and `port_b` then talk to the device registered under that group.
//! Group 00 selects nothing. A data-port access with no device in the selected
//! group reads `unmapped_read` and ignores writes. /CLEAR sets the group to 00.

/// A device in a group, reached through the expander's two data ports.
use std::any::Any;

use crate::event::MediaDevice;

pub(crate) trait GroupDevice {
    fn a_in(&mut self) -> u8;
    fn a_out(&mut self, val: u8);
    fn b_in(&mut self) -> u8;
    fn b_out(&mut self, val: u8);
    /// /CLEAR.
    fn reset(&mut self);
    /// Advance by `cycles` machine cycles.
    fn tick(&mut self, _cycles: u32) {}
    /// The device's store failed since the last call (reported to the host).
    fn take_error(&mut self) -> Option<MediaDevice> {
        None
    }
    /// The device read or wrote a block since the last call.
    fn take_activity(&mut self) -> Option<MediaDevice> {
        None
    }
    /// For finding a concrete device again after it was registered.
    fn as_any(&mut self) -> &mut dyn Any;
    fn as_any_ref(&self) -> &dyn Any;
}

pub(crate) struct Expander {
    group: u8,
    devices: Vec<(u8, Box<dyn GroupDevice>)>,
}

impl Expander {
    pub fn new() -> Self {
        Expander {
            group: 0,
            devices: Vec::new(),
        }
    }

    /// Register a device under a nonzero, unused group. The SD card and IDE
    /// controller (tasks 6 and 7) are the callers; until they exist only tests are.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn add(&mut self, group: u8, dev: Box<dyn GroupDevice>) -> Result<(), String> {
        if group == 0 {
            return Err("group 00 selects nothing".into());
        }
        if self.devices.iter().any(|(g, _)| *g == group) {
            return Err(format!("group {group:02X} is already in use"));
        }
        self.devices.push((group, dev));
        Ok(())
    }

    /// The device of type T registered under group.
    pub fn find<T: 'static>(&mut self, group: u8) -> Option<&mut T> {
        self.devices
            .iter_mut()
            .find(|(g, _)| *g == group)
            .and_then(|(_, d)| d.as_any().downcast_mut::<T>())
    }

    /// Devices that touched their disk since the last call.
    pub fn take_activity(&mut self) -> Vec<MediaDevice> {
        self.devices
            .iter_mut()
            .filter_map(|(_, d)| d.take_activity())
            .collect()
    }

    /// Like find, without needing mutable access.
    pub fn find_ref<T: 'static>(&self, group: u8) -> Option<&T> {
        self.devices
            .iter()
            .find(|(g, _)| *g == group)
            .and_then(|(_, d)| d.as_any_ref().downcast_ref::<T>())
    }

    /// Devices whose store failed since the last call.
    pub fn take_errors(&mut self) -> Vec<MediaDevice> {
        self.devices
            .iter_mut()
            .filter_map(|(_, d)| d.take_error())
            .collect()
    }

    pub fn group(&self) -> u8 {
        self.group
    }

    pub fn select(&mut self, group: u8) {
        self.group = group;
    }

    fn current(&mut self) -> Option<&mut (dyn GroupDevice + 'static)> {
        let g = self.group;
        self.devices
            .iter_mut()
            .find(|(n, _)| *n == g)
            .map(|(_, d)| d.as_mut())
    }

    pub fn a_in(&mut self, floating: u8) -> u8 {
        self.current().map_or(floating, |d| d.a_in())
    }

    pub fn b_in(&mut self, floating: u8) -> u8 {
        self.current().map_or(floating, |d| d.b_in())
    }

    pub fn a_out(&mut self, val: u8) {
        if let Some(d) = self.current() {
            d.a_out(val);
        }
    }

    pub fn b_out(&mut self, val: u8) {
        if let Some(d) = self.current() {
            d.b_out(val);
        }
    }

    /// /CLEAR: group 00 and every device reset.
    pub fn reset(&mut self) {
        self.group = 0;
        for (_, d) in &mut self.devices {
            d.reset();
        }
    }

    pub fn tick(&mut self, cycles: u32) {
        for (_, d) in &mut self.devices {
            d.tick(cycles);
        }
    }
}

// ------------------------------------------------------------------ snapshots

impl Expander {
    pub(crate) fn restore_group(&mut self, group: u8) {
        self.group = group;
    }
}
#[cfg(test)]
pub(crate) mod tests_support {
    use super::GroupDevice;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Records accesses and answers with fixed bytes. Shares its log so a test can
    /// look at it after boxing.
    #[derive(Default)]
    pub struct Probe {
        pub log: Rc<RefCell<Vec<String>>>,
        pub a: u8,
        pub b: u8,
    }

    impl GroupDevice for Probe {
        fn a_in(&mut self) -> u8 {
            self.log.borrow_mut().push("a_in".into());
            self.a
        }
        fn a_out(&mut self, v: u8) {
            self.log.borrow_mut().push(format!("a_out {v:02X}"));
        }
        fn b_in(&mut self) -> u8 {
            self.log.borrow_mut().push("b_in".into());
            self.b
        }
        fn b_out(&mut self, v: u8) {
            self.log.borrow_mut().push(format!("b_out {v:02X}"));
        }
        fn reset(&mut self) {
            self.log.borrow_mut().push("reset".into());
        }
        fn tick(&mut self, c: u32) {
            self.log.borrow_mut().push(format!("tick {c}"));
        }
        fn as_any(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn as_any_ref(&self) -> &dyn std::any::Any {
            self
        }
    }
}
