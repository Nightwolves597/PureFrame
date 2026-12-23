//! Which Windows services stop during a game. They're stopped, never disabled, and started again after.
//!
//! Only services on USELESS or MORE ever stop. One that isn't listed keeps running: Windows and drivers have hundreds,
//! and guessing wrong costs someone their Wi-Fi. LOCKED ones can't be stopped at all, not even by your own close list.

/// Services a game never needs, and what they do in plain words.
const USELESS: &[(&str, &str)] = &[
    ("SysMain", "SysMain (preloading apps into RAM)"),
    ("WSearch", "Windows Search indexing"),
    ("DiagTrack", "Telemetry"),
    ("dmwappushservice", "Telemetry push"),
    ("DoSvc", "Delivery Optimization (sharing updates with other PCs)"),
    ("wuauserv", "Windows Update"),
    ("UsoSvc", "Update Orchestrator"),
    ("BITS", "Background downloads"),
    ("WerSvc", "Error reporting"),
    ("PcaSvc", "Program Compatibility Assistant"),
    ("MapsBroker", "Offline maps downloads"),
    ("Spooler", "Printing"),
    ("Fax", "Fax"),
    ("TrkWks", "Shortcut link tracking"),
    ("WMPNetworkSvc", "Media sharing"),
    ("RetailDemo", "Store demo mode"),
    ("wisvc", "Windows Insider"),
    ("edgeupdate", "Edge updater"),
    ("edgeupdatem", "Edge updater"),
    ("MicrosoftEdgeElevationService", "Edge helper"),
    ("gupdate", "Google updater"),
    ("gupdatem", "Google updater"),
    ("brave", "Brave updater"),
    ("bravem", "Brave updater"),
    ("MozillaMaintenance", "Firefox updater"),
    ("HpTouchpointAnalyticsService", "HP telemetry"),
    ("PrintNotify", "Printer notifications"),
    ("WalletService", "Wallet"),
    ("diagnosticshub.standardcollector.service", "Diagnostics collector"),
    ("SharedRealitySvc", "Spatial data (mixed reality)"),
    ("ClickToRunSvc", "Office updates"),
    ("AdobeARMservice", "Adobe updater"),
    ("AGMService", "Adobe licensing check"),
    ("AGSService", "Adobe licensing check"),
];

/// Smaller ones, stopped too with "stop more of Windows" on.
const MORE: &[(&str, &str)] = &[
    ("WSAIFabricSvc", "Windows AI"),
    ("AarSvc", "Voice assistants"),
    ("whesvc", "Windows health reports"),
    ("InventorySvc", "App inventory for updates"),
    ("WaaSMedicSvc", "Windows Update repair"),
    ("wuqisvc", "Update quality reports"),
    ("PushToInstall", "Installing Store apps from the web"),
    ("AppReadiness", "First-time setup of Store apps"),
    ("OneSyncSvc", "Mail, calendar and contacts sync"),
    ("PimIndexMaintenanceSvc", "Contacts search"),
    ("UnistoreSvc", "Contacts and calendar storage"),
    ("UserDataSvc", "Contacts and calendar access"),
    ("MessagingService", "Text messages"),
    ("PrintWorkflowUserSvc", "Printing"),
    ("PrintDeviceConfigurationService", "Printing"),
    ("PrintScanBrokerService", "Printing"),
    ("stisvc", "Scanners"),
    ("wercplsupport", "Error reports page"),
    ("LxpSvc", "Language pack downloads"),
    ("UALSVC", "Usage logging"),
];

/// Internet and Bluetooth, down to the parts that find devices and fix connections. In lower case.
const LOCKED: &[&str] = &[
    "nsi", "dhcp", "dnscache", "nlasvc", "netprofm", "netman", "netsetupsvc", "ncbservice", "ncasvc", "ncdautosetup", "wlansvc", "wcmsvc",
    "wwansvc", "wlpasvc", "dot3svc", "eaphost", "winhttpautoproxysvc", "iphlpsvc", "lmhosts", "ipxlatcfgsvc", "rasman", "rasauto", "sstpsvc",
    "tapisrv", "ikeext", "policyagent", "remoteaccess", "sharedaccess", "icssvc", "rmsvc", "qwave", "bfe", "mpssvc", "lanmanworkstation",
    "lanmanserver", "dusmsvc", "ssdpsrv", "upnphost", "fdphost", "fdrespub", "lltdsvc", "wfdsconmgrsvc", "dps", "wdiservicehost", "wdisystemhost",
    "lfsvc", "phonesvc", "cdpsvc", "cdpusersvc", "bthserv", "btagservice", "bthavctpsvc", "bluetoothuserservice", "devicesflowusersvc",
    "devicepickerusersvc", "deviceassociationservice", "deviceassociationbrokersvc", "devquerybroker", "deviceinstall", "dsmsvc", "plugplay",
    "hns", "vmcompute", "vmms", "nvagent",
];
/// The same for drivers' own services, whatever the brand calls them.
const LOCKED_WORDS: &[&str] = &["wlan", "wifi", "wi-fi", "wireless", "bluetooth", "bth", "btman", "mtkbt", "ibtsiva", "wwan", "ethernet", "killer"];

/// Services for one signed-in person get a random ending: OneSyncSvc_1a2b3c.
fn base_name(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((base, end)) if end.len() >= 4 && end.bytes().all(|b| b.is_ascii_hexdigit()) => base,
        _ => name,
    }
}

fn find(list: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    list.iter().find(|s| s.0.eq_ignore_ascii_case(base_name(name))).map(|s| s.1)
}

/// What it does, if it's one that never helps a game. These are stopped again if they come back mid-game.
pub fn useless(name: &str) -> Option<&'static str> {
    if name.starts_with("GoogleUpdater") {
        return Some("Google updater"); // its name includes the version
    }
    find(USELESS, name)
}

/// The same for the longer list.
pub fn more(name: &str) -> Option<&'static str> {
    find(MORE, name)
}

/// Never stopped, whoever asks.
pub fn locked(name: &str) -> bool {
    let n = base_name(name).to_lowercase();
    LOCKED.contains(&n.as_str()) || is_wireless(&n)
}

/// Whether a name (in lower case) belongs to a Wi-Fi, Bluetooth or network card.
pub fn is_wireless(n: &str) -> bool {
    LOCKED_WORDS.iter().any(|w| n.contains(w))
}

/// Notices when a connection that worked before the boost is gone.
#[derive(Default)]
pub struct ConnectionWatch {
    before: Vec<u32>,
    misses: u32,
}

impl ConnectionWatch {
    pub fn new(up: Vec<u32>) -> Self {
        ConnectionWatch { before: up, misses: 0 }
    }

    /// True once, after two looks in a row without one of them.
    pub fn lost(&mut self, up: &[u32]) -> bool {
        self.misses = if self.before.iter().all(|b| up.contains(b)) { 0 } else { self.misses + 1 };
        self.misses == 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internet_and_bluetooth_can_never_be_stopped() {
        for n in [
            "WlanSvc", "Dhcp", "WFDSConMgrSvc", "DevQueryBroker", "bthserv", "BluetoothUserService_5f3a1", "BTAGService", "DPS", "RtkBtManServ",
            "MtkBtService", "Intel(R) Wireless Bluetooth(R) Service", "Killer Network Service", "ibtsiva", "CDPUserSvc_12ab4",
        ] {
            assert!(locked(n), "{n}");
        }
        for (n, _) in USELESS.iter().chain(MORE) {
            assert!(!locked(n), "{n} would never stop");
        }
        assert!(LOCKED.iter().all(|n| *n == n.to_lowercase()));
    }

    #[test]
    fn what_is_not_listed_is_left_alone() {
        for n in ["Audiosrv", "SomeNewWindowsService", "SensorService", "ShellHWDetection", "WinDefend", "MyVpn"] {
            assert!(useless(n).is_none() && more(n).is_none(), "{n}");
        }
    }

    #[test]
    fn names_are_matched_whatever_their_ending_or_case() {
        assert_eq!(base_name("CDPUserSvc_4f2c1"), "CDPUserSvc");
        assert_eq!(base_name("some_service"), "some_service");
        assert_eq!(more("OneSyncSvc_4f2c1"), Some("Mail, calendar and contacts sync"));
        assert_eq!(useless("GoogleUpdaterService144.0.7547.0"), Some("Google updater"));
        assert_eq!(useless("spooler"), Some("Printing"));
    }

    #[test]
    fn a_lost_connection_is_noticed_once_and_a_blip_is_not() {
        let mut w = ConnectionWatch::new(vec![4, 9]);
        assert!(!w.lost(&[4, 9, 12]));
        assert!(!w.lost(&[4]));
        assert!(!w.lost(&[9, 4]));
        assert!(!w.lost(&[4]));
        assert!(w.lost(&[4]));
        assert!(!w.lost(&[4]));
        assert!(!ConnectionWatch::new(vec![]).lost(&[]));
    }
}
