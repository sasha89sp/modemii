mod builder_prefs;
mod contacts_debug;
mod excel;
mod profiler_webdav;
mod scenarios;
mod settings_sync;

use crate::app_state::AppRuntime;
use crate::AppStore;

pub fn wire_tools_callbacks(store: &AppStore<'_>, state: &AppRuntime) {
    scenarios::wire_scenarios(store, state);
    excel::wire_excel(store, state);
    contacts_debug::wire_contacts_and_debug(store, state);
    profiler_webdav::wire_profiler_and_webdav(store, state);
    builder_prefs::wire_prefs_and_builder(store, state);
    settings_sync::wire_stage2_settings_and_sync(store, state);
}
