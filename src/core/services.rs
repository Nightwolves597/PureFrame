//! Which Windows services stop during a game. They're stopped, never disabled, and started again after.
//!
//! Two lists. EXTRAS are stopped by name. With "only what Windows needs" on, every other service that's part of Windows
//! stops too, unless it's in NEEDED. Services of other programs only stop if they're in EXTRAS or on your close list:
//! an unknown one could be a VPN, an anti-cheat or a driver.

/// Services a game never needs, and what they do in plain words. These are stopped again if they come back mid-game.
const EXTRAS: &[(&str, &str)] = &[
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
    ("SSDPSRV", "Network device discovery"),
    ("PhoneSvc", "Phone service"),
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
    ("DusmSvc", "Data usage tracking"),
    ("lfsvc", "Location service"),
    ("WalletService", "Wallet"),
    ("diagnosticshub.standardcollector.service", "Diagnostics collector"),
    ("SharedRealitySvc", "Spatial data (mixed reality)"),
    ("ClickToRunSvc", "Office updates"),
    ("AdobeARMservice", "Adobe updater"),
    ("AGMService", "Adobe licensing check"),
    ("AGSService", "Adobe licensing check"),
];

/// Parts of Windows that keep running, in lower case.
const NEEDED: &[&str] = &[
    // the core: processes, sign-in, permissions, settings, logs, scheduled tasks
    "rpcss", "rpceptmapper", "dcomlaunch", "lsm", "samss", "netlogon", "plugplay", "power", "profsvc", "usermanager", "gpsvc",
    "coremessagingregistrar", "systemeventsbroker", "brokerinfrastructure", "timebrokersvc", "eventlog", "eventsystem", "sens",
    "schedule", "winmgmt", "appinfo", "seclogon", "staterepository", "camsvc", "keyiso", "cryptsvc", "vaultsvc", "efs", "w32time",
    "dssvc", "comsysapp", "trustedinstaller", "msiserver", "sppsvc",
    // getting back in from the lock screen
    "ngcsvc", "ngcctnrsvc", "wbiosrvc", "certpropsvc", "scardsvr", "scdeviceenum", "credentialenrollmentmanagerusersvc",
    // sound, camera, recording, media keys
    "audiosrv", "audioendpointbuilder", "midisrv", "frameserver", "frameservermonitor", "bcastdvruserservice", "captureservice", "npsmsvc",
    // screen, brightness, night light, fonts
    "themes", "displayenhancementservice", "dispbrokerdesktopsvc", "graphicsperfsvc", "fontcache", "fontcache3.0.0.0", "cdpusersvc",
    // keyboard, mouse, controllers, Bluetooth, plugging things in
    "hidserv", "tabletinputservice", "textinputmanagementservice", "gameinputsvc", "bthserv", "btagservice", "bthavctpsvc",
    "bluetoothuserservice", "deviceassociationservice", "deviceassociationbrokersvc", "devicesflowusersvc", "deviceinstall", "dsmsvc",
    // internet: cable, Wi-Fi, mobile, VPN, hotspot, voice quality
    "nsi", "dhcp", "dnscache", "nlasvc", "netprofm", "wlansvc", "wcmsvc", "wwansvc", "wlpasvc", "winhttpautoproxysvc", "iphlpsvc",
    "lmhosts", "ipxlatcfgsvc", "ncbservice", "ncasvc", "ncdautosetup", "netsetupsvc", "netman", "dot3svc", "eaphost", "rasman",
    "rasauto", "sstpsvc", "ikeext", "policyagent", "remoteaccess", "sharedaccess", "icssvc", "rmsvc", "qwave",
    // security
    "bfe", "mpssvc", "windefend", "wdnissvc", "mdcoresvc", "sense", "wscsvc", "securityhealthservice", "sgrmbroker", "webthreatdefsvc",
    "webthreatdefusersvc", "appidsvc", "bdesvc", "wpcmonsvc", "localkdc",
    // Xbox, the Store and Microsoft sign-in (many games won't start or save without them)
    "xblauthmanager", "xblgamesave", "xboxnetapisvc", "xboxgipsvc", "gamingservices", "gamingservicesnet", "tokenbroker", "wlidsvc",
    "clipsvc", "licensemanager", "appxsvc", "installservice", "storsvc", "entappsvc",
    // notifications
    "wpnservice", "wpnuserservice", "udkusersvc",
    // disks, shared folders, backups: stopping one halfway could lose something
    "vds", "smphost", "msiscsi", "vss", "swprv", "wbengine", "sdrsvc", "fhsvc", "cscservice", "workfolderssvc", "webclient",
    "lanmanworkstation", "lanmanserver", "dfsr", "nfsclnt",
    // someone else may be relying on these: web servers, remote desktop, a company's or a parent's rules
    "w3svc", "was", "apphostsvc", "w3logsvc", "termservice", "umrdpservice", "sessionenv", "winrm", "dmenrollmentsvc", "uevagentservice", "assignedaccessmanagersvc",
    // virtual machines and WSL, which PureFrame pauses instead of stopping
    "vmcompute", "vmms", "hns", "hvhost", "nvagent", "wslservice", "lxssmanager", "p9rdrservice",
];
/// Windows running inside a virtual machine, talking to the PC it runs on.
const NEEDED_PREFIXES: &[&str] = &["vmic"];

/// Services for one signed-in person get a random ending: OneSyncSvc_1a2b3c.
fn base_name(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((base, end)) if end.len() >= 4 && end.bytes().all(|b| b.is_ascii_hexdigit()) => base,
        _ => name,
    }
}

/// What it does, if it's one a game never needs.
pub fn extra(name: &str) -> Option<&'static str> {
    if name.starts_with("GoogleUpdater") {
        return Some("Google updater"); // its name includes the version
    }
    EXTRAS.iter().find(|s| s.0.eq_ignore_ascii_case(name)).map(|s| s.1)
}

/// Whether a service that's part of Windows has to keep running.
pub fn needed(name: &str) -> bool {
    let n = base_name(name).to_lowercase();
    NEEDED.contains(&n.as_str()) || NEEDED_PREFIXES.iter().any(|p| n.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_windows_needs_is_kept_and_the_rest_is_not() {
        for n in ["Audiosrv", "WlanSvc", "Dhcp", "WinDefend", "XblAuthManager", "BluetoothUserService_5f3a1", "vmicheartbeat", "TokenBroker"] {
            assert!(needed(n), "{n}");
        }
        for n in ["SysMain", "OneSyncSvc_5f3a1", "WdiSystemHost", "DPS", "cbdhsvc_12ab4", "InventorySvc"] {
            assert!(!needed(n), "{n}");
        }
    }

    #[test]
    fn the_two_lists_never_disagree() {
        for (n, _) in EXTRAS {
            assert!(!needed(n), "{n} is in both");
        }
        for n in NEEDED {
            assert_eq!(*n, n.to_lowercase());
        }
    }

    #[test]
    fn personal_services_lose_their_random_ending_and_others_keep_their_name() {
        assert_eq!(base_name("CDPUserSvc_4f2c1"), "CDPUserSvc");
        assert_eq!(base_name("some_service"), "some_service");
        assert_eq!(extra("GoogleUpdaterService144.0.7547.0"), Some("Google updater"));
        assert_eq!(extra("spooler"), Some("Printing"));
    }
}
