mod network;
mod sms;
mod ussd;
mod voice;

use crate::app_state::AppRuntime;
use crate::AppStore;

pub fn wire_modem_callbacks(store: &AppStore<'_>, state: &AppRuntime) {
    network::wire_network_and_multimodem(store, state);
    sms::wire_sms(store, state);
    ussd::wire_ussd(store, state);
    voice::wire_voice(store, state);
}
