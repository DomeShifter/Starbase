//! Card 701: what an upload does when the connection breaks or the sign-in ended (to be written).

use super::*;

#[cfg_attr(not(test), allow(dead_code))]
impl UploadBatch {
    pub fn paused(&self) -> bool {
        false
    }
    pub fn signed_in(&mut self, _times: u32) {}
    pub fn waits_for_sign_in(&self) -> bool {
        false
    }
    pub fn leave_to(&mut self, _other: &UploadBatch) {}
}
