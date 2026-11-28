mod contacts_debug;
mod scenarios_excel;
mod settings_sync;
mod system_builder;

use crate::app_state::AppRuntime;
use crate::AppStore;

pub fn wire_tools_callbacks(store: &AppStore<'_>, state: &AppRuntime) {
    scenarios_excel::wire_scenarios_and_excel(store, state);
    contacts_debug::wire_contacts_and_debug(store, state);
    system_builder::wire_system_and_builder(store, state);
    settings_sync::wire_stage2_settings_and_sync(store, state);
}
