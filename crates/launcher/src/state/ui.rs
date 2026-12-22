use cobble_core::game::diagnose::CrashDiagnosis;
use cobble_core::instances::Instance;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Home,
    Discover,
}

#[derive(Clone, Debug)]
pub struct IncompatibleModal {
    pub instance_id: String,
    pub names: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CrashModal {
    pub instance_id: String,
    pub instance_name: String,
    pub diagnosis: CrashDiagnosis,
}

#[derive(Default)]
pub struct UiState {
    pub view: View,
    pub drawer: bool,
    pub settings_open: bool,
    pub profiles_open: bool,
    pub creating: bool,
    pub duplicating: Option<Instance>,
    pub incompatible: Option<IncompatibleModal>,
    pub crash: Option<CrashModal>,
    pub pending_play_after_sign_in: Option<String>,
}

impl UiState {
    pub fn set_view(&mut self, view: View) {
        if self.view == view {
            return;
        }
        self.view = view;
        if view == View::Discover {
            self.drawer = false;
        }
    }

    pub fn open_creating(&mut self) {
        self.creating = true;
        self.drawer = false;
        self.settings_open = false;
    }

    pub fn open_settings(&mut self) {
        self.settings_open = true;
        self.drawer = false;
        self.creating = false;
        self.profiles_open = false;
    }

    pub fn discover(&mut self) {
        self.set_view(View::Discover);
        self.creating = false;
    }

    pub fn has_modal(&self) -> bool {
        self.creating
            || self.settings_open
            || self.profiles_open
            || self.duplicating.is_some()
            || self.incompatible.is_some()
            || self.crash.is_some()
    }

    pub fn close_topmost(&mut self) -> bool {
        if self.duplicating.is_some() {
            self.duplicating = None;
            return true;
        }
        if self.incompatible.is_some() {
            self.incompatible = None;
            return true;
        }
        if self.crash.is_some() {
            self.crash = None;
            return true;
        }
        if self.settings_open {
            self.settings_open = false;
            return true;
        }
        if self.creating {
            self.creating = false;
            return true;
        }
        if self.profiles_open {
            self.profiles_open = false;
            return true;
        }
        if self.drawer {
            self.drawer = false;
            return true;
        }
        false
    }
}
