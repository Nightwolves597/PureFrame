//! Built-in knowledge about common Windows processes. Everything here is lower case: names are compared in lower case.
//! Families with many helper executables are matched by how their name starts.
//! Pull requests adding entries are welcome: keep the comments.

use super::Category;

fn starts(name: &str, list: &[&str]) -> bool {
    list.iter().any(|p| name.starts_with(p))
}

fn has_any(name: &str, list: &[&str]) -> bool {
    list.iter().any(|t| name.contains(t))
}

// ---------------------------------------------------------------- Windows itself (never touched)
const CRITICAL: &[&str] = &[
    // kernel, session, logon
    "system", "idle", "registry", "secure system", "memory compression", "smss.exe", "csrss.exe",
    "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "lsaiso.exe", "fontdrvhost.exe",
    "dwm.exe", "logonui.exe", "userinit.exe", "consent.exe", "lockapp.exe",
    // service hosts, brokers, system helpers
    "svchost.exe", "dllhost.exe", "runtimebroker.exe", "taskhostw.exe", "sihost.exe", "conhost.exe",
    "openconsole.exe", "wudfhost.exe", "wmiprvse.exe", "unsecapp.exe", "dashost.exe", "spoolsv.exe",
    "audiodg.exe", "backgroundtaskhost.exe", "useroobebroker.exe", "credentialuibroker.exe",
    "systemsettingsbroker.exe", "aggregatorhost.exe", "rundll32.exe", "msiexec.exe", "trustedinstaller.exe",
    "tiworker.exe", "mousocoreworker.exe", "werfault.exe", "wermgr.exe", "searchindexer.exe",
    "searchprotocolhost.exe", "searchfilterhost.exe", "sppsvc.exe", "ngciso.exe", "smartscreen.exe",
    "wlanext.exe", "dataexchangehost.exe", "midisrv.exe", "vmmem", "vmmemwsl", "vmcompute.exe",
    "windowspackagemanagerserver.exe", "appinstaller.exe",
    // text input and IMEs
    "ctfmon.exe", "chsime.exe", "textinputhost.exe", "tabtip.exe", "imecfmui.exe",
    "windowsinternal.composableshell.experiences.textinput.inputapp.exe",
    // shell
    "explorer.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe", "shellhost.exe",
    "applicationframehost.exe", "screenclippinghost.exe",
    // another PureFrame instance
    "pureframe.exe",
];

// ---------------------------------------------------------------- Windows extras (closed during games; Windows starts them again when needed)

/// Parts of Windows a game never needs: search, widgets, Phone Link and cross-device helpers. They hold
/// RAM and some VRAM (Search and Widgets draw with WebView2). Ending them is harmless: Windows starts them
/// again the next time you open Start search or the widgets board, so they're never reopened by hand.
const WINDOWS_EXTRAS: &[&str] = &[
    "searchhost.exe", "searchapp.exe", "widgets.exe", "widgetservice.exe", "widgetboard.exe",
    "phoneexperiencehost.exe", "yourphone.exe", "yourphoneserver.exe", "crossdeviceresume.exe",
    "crossdeviceservice.exe", "copilot.exe", "m365copilot.exe", "microsoft.copilot.exe",
    "gamebarftserver.exe", "msteamsupdate.exe", "onedrive.standaloneupdater.exe",
    "microsoftedgeupdate.exe", "compattelrunner.exe", "devicecensus.exe", "hxtsr.exe",
];

/// Parts of the Start menu, lock screen and pop-ups that wait in RAM for the next time you open them. They're started
/// again right then, so they're only ended with "only what Windows needs" on.
const WINDOWS_ON_DEMAND: &[&str] = &[
    "startmenuexperiencehost.exe", "shellexperiencehost.exe", "lockapp.exe", "screenclippinghost.exe", "useroobebroker.exe",
    "systemsettingsbroker.exe",
];

// ---------------------------------------------------------------- Security software
const SECURITY: &[&str] = &[
    // Microsoft Defender
    "msmpeng.exe", "nissrv.exe", "mpdefendercoreservice.exe", "mpcmdrun.exe", "securityhealthsystray.exe",
    "securityhealthservice.exe", "securityhealthhost.exe", "sgrmbroker.exe",
    // third-party antivirus
    "avastui.exe", "avastsvc.exe", "afwserv.exe", "avgui.exe", "avgsvc.exe", "avira.systray.exe",
    "bdagent.exe", "bdservicehost.exe", "vsserv.exe", "bdredline.exe", "egui.exe", "ekrn.exe",
    "avp.exe", "avpui.exe", "mbam.exe", "mbamservice.exe", "mbamtray.exe", "mcuicnt.exe", "mcshield.exe",
    "mfemms.exe", "mfevtps.exe", "modulecoreservice.exe", "nortonsecurity.exe", "ns.exe", "nortonui.exe",
    "sophosui.exe", "sophoshealth.exe", "uiseagnt.exe", "wrsa.exe", "psuaservice.exe", "psuamain.exe",
    "zatray.exe", "f-secure.exe", "fshoster32.exe", "fshoster64.exe", "hmpalert.exe", "hitmanpro.alert.exe",
    // password managers' system helpers stay running; the apps themselves are ordinary apps
    "keepassxc-proxy.exe",
    // McAfee, Lenovo / OEM security helpers
    "uihost.exe", "mcapexe.exe", "mfevtps.exe", "mcafee.webadvisor.exe",
    "defendersessionhelper.exe",
];
const SECURITY_PREFIXES: &[&str] = &[
    "mcafee", "msmp", "mpdefender", "defender", "norton", "kaspersky",
];

// ---------------------------------------------------------------- Anti-cheat (closing these gets you kicked or banned)
const ANTI_CHEAT: &[&str] = &[
    "vgc.exe", "vgtray.exe", "ace-tray.exe", "gamemon.des", "gamemon64.des", "eac_launcher.exe",
    "start_protected_game.exe", "xm.exe", "nprotect.exe", "zakynthos.exe", "mhyprot.exe",
];
const ANTI_CHEAT_TOKENS: &[&str] = &[
    "anticheat", "easyanticheat", "battleye", "beservice", "faceit", "sguard", "pnkbstr", "xigncode",
    "gameguard", "eaanticheat", "esportal",
];

// ---------------------------------------------------------------- Game launchers and stores
const LAUNCHERS: &[&str] = &[
    // Steam
    "steam.exe", "steamwebhelper.exe", "steamservice.exe", "gameoverlayui.exe", "gameoverlayui64.exe",
    // Epic
    "epicgameslauncher.exe", "epicwebhelper.exe", "epiconlineservicesuserhelper.exe",
    "epiconlineserviceshost.exe", "eosoverlayrenderer-win64-shipping.exe", "unrealcefsubprocess.exe",
    // Battle.net
    "battle.net.exe", "blizzard battle.net.exe", "agent.exe", "blizzardbrowser.exe",
    // EA
    "eadesktop.exe", "eabackgroundservice.exe", "ealocalhostsvc.exe", "eaconnect_microsoft.exe",
    "origin.exe", "originwebhelperservice.exe", "igoproxy64.exe",
    // Ubisoft
    "upc.exe", "uplaywebcore.exe", "ubisoftconnect.exe", "ubisoftgamelauncher.exe", "ubisoftgamelauncher64.exe",
    "uplayservice.exe",
    // Riot
    "riotclientservices.exe", "riotclientux.exe", "riotclientuxrender.exe", "riotclientcrashhandler.exe",
    "leagueclient.exe", "leagueclientux.exe", "leagueclientuxrender.exe",
    // GOG
    "galaxyclient.exe", "galaxyclient helper.exe", "galaxycommunication.exe", "gogrepair.exe",
    // Xbox / Microsoft Store gaming
    "xboxpcapp.exe", "xboxpcappft.exe", "xboxapp.exe", "gamingservices.exe", "gamingservicesnet.exe",
    "xboxappservices.exe", "xboxpctray.exe",
    // Rockstar
    "rockstarservice.exe", "socialclubhelper.exe", "launcherpatcher.exe",
    // others
    "amazongames.exe", "amazon games ui.exe", "itch.exe", "playnite.desktopapp.exe", "playnite.fullscreenapp.exe",
    "hoyoplay.exe", "wgc.exe", "minecraftlauncher.exe", "bsglauncher.exe", "heroiclauncher.exe",
    "launchbox.exe", "bigbox.exe", "gog galaxy.exe", "paradox launcher.exe", "arc.exe.launcher",
    "wemod.exe", "overwolf.exe",
    // Minecraft launchers and mod managers (they start the game)
    "prismlauncher.exe", "multimc.exe", "atlauncher.exe", "curseforge.exe", "lunar client.exe",
    "modrinth app.exe", "badlion client.exe", "feather launcher.exe", "vortex.exe", "modorganizer.exe",
    "nexusmods.app.exe", "r2modman.exe", "thunderstore mod manager.exe", "garena.exe",
];
const LAUNCHER_PATH_MARKERS: &[&str] = &[
    r"\rockstar games\launcher\", r"\hoyoplay\", r"\steam\bin\cef\", r"\battle.net\",
    r"\riot games\riot client\", r"\ea desktop\", r"\ubisoft game launcher\upc",
];

// ---------------------------------------------------------------- Monitoring and performance overlays
const MONITORING: &[&str] = &[
    "msiafterburner.exe", "rtss.exe", "rtsshooksloader.exe", "rtsshooksloader64.exe", "encoderserver.exe",
    "encoderserver64.exe", "hwinfo.exe", "hwinfo32.exe", "hwinfo64.exe", "capframex.exe", "hwmonitor.exe",
    "hwmonitor_x64.exe", "occt.exe", "fpsmonitor.exe", "librehardwaremonitor.exe", "openhardwaremonitor.exe",
    "coretemp.exe", "aida64.exe", "taskmgr.exe", "procexp.exe", "procexp64.exe", "systeminformer.exe",
    "processhacker.exe", "perfmon.exe", "resmon.exe", "pureframe-monitor.exe",
    // tools that run alongside a game (frame generation, scaling, injectors, tuning)
    "losslessscaling.exe", "magpie.exe", "skif.exe", "borderlessgaming.exe", "processlasso.exe",
    "processgovernor.exe", "islc.exe", "intelligent standby list cleaner islc.exe", "settimerresolution.exe",
    "timerresolution.exe",
    // GPU vendor overlays and metrics
    "nvidia overlay.exe", "nvidia share.exe", "radeonsoftware.exe", "amdrsserv.exe", "amdrssrcext.exe",
    "intelgraphicssoftware.exe", "arccontrol.exe",
    // Xbox Game Bar (performance widget, also needed by some Xbox games)
    "gamebar.exe", "gamebarftserver.exe", "gamebarpresencewriter.exe", "xboxgamebarwidgets.exe",
    "xboxgamebarspotify.exe",
];
const MONITORING_PREFIXES: &[&str] = &[
    "presentmon", "gpu-z", "frameview", "hwinfo", "capframex", "rtss", "msiafterburner", "fpsvr",
];

// ---------------------------------------------------------------- Hardware: drivers, audio, input, cooling, RGB
const HARDWARE: &[&str] = &[
    // GPU driver helpers
    "nvcontainer.exe", "nvdisplay.container.exe", "nvsphelper64.exe", "nvidia web helper.exe",
    "atiesrxx.exe", "atieclxx.exe", "amdfendrsr.exe", "amdow.exe", "cncmd.exe", "aaeventmonitor.exe",
    "igfxem.exe", "igfxhk.exe", "igfxtray.exe", "igfxcuiservice.exe", "igfxext.exe",
    // audio
    "rtkaudioservice64.exe", "rtkaudueservice64.exe", "rtkauduservice64.exe", "ravbg64.exe", "ravcpl64.exe",
    "dtsapo4service.exe", "wavesvc64.exe", "wavessyssvc64.exe", "maxxaudiopro.exe", "dolbydax2api.exe",
    "dolbydax3api.exe", "sonicstudio3.exe", "wavelink.exe", "wavelinkse.exe", "voicemod.exe",
    "voicemoddesktop.exe", "nvidia broadcast.exe", "nvbroadcast.container.exe", "nvidia rtx voice.exe",
    "krisp.exe", "sonar.exe", "soundswitch.exe", "eartrumpet.exe", "fxsound.exe", "boom3d.exe",
    // input devices, macros, controllers, key remapping
    "lghub.exe", "lghub_agent.exe", "lghub_system_tray.exe", "lghub_updater.exe", "logioptionsplus_agent.exe",
    "logioptionsplus_appbroker.exe", "icue.exe", "corsair.service.exe", "corsair.service.displayadapter.exe",
    "icuedevicepluginhost.exe", "steelseriesgg.exe", "steelseriesengine.exe", "steelseriesggclient.exe",
    "steelseriesprism.exe", "ngenuity.exe", "glorious core.exe", "wootility.exe", "ds4windows.exe",
    "dsx.exe", "x360ce.exe", "rewasdengine.exe", "rewasdtray.exe", "rewasdservice.exe", "joytokey.exe",
    "autohotkey.exe", "autohotkey32.exe", "autohotkey64.exe", "autohotkeyux.exe", "autohotkeyu64.exe",
    "autohotkeyu32.exe", "streamdeck.exe", "syntpenh.exe", "syntphelper.exe", "etdctrl.exe",
    "etdctrlhelper.exe", "wacom_tablet.exe", "wacomhost.exe", "pen_tablet.exe", "wtabletservicepro.exe",
    "vjoyconf.exe", "hidhide.exe", "steam input.exe",
    // cooling, fan curves, power and laptop control centers
    "armourycrate.exe", "armourycrate.usersessionhelper.exe", "asusoptimization.exe", "ghelper.exe",
    "g-helper.exe", "msi.centralserver.exe", "msi center.exe", "mysticlight.exe", "lenovovantageservice.exe",
    "lenovovantage.exe", "legionzone.exe", "lenovolegiontoolkit.exe", "awcc.exe", "alienwarecommandcenter.exe",
    "omencommandcenterbackground.exe", "hp.omen.omencommandcenter.exe", "nitrosense.exe", "predatorsense.exe",
    "fancontrol.exe", "nzxt cam.exe", "cam_helper.exe", "throttlestop.exe", "amdryzenmaster.exe",
    "perftune.exe", "xtucli.exe", "argusmonitor.exe", "speedfan.exe", "openrgb.exe", "signalrgb.exe",
    "lightingservice.exe", "gcc.exe", "aorusengine.exe", "precisionx_x64.exe", "precision x1.exe",
    "trixx.exe", "clevo control center.exe", "controlcenter.exe", "dragoncenter.exe",
    // screen color (closing these snaps the display colors back mid-game)
    "flux.exe", "lightbulb.exe", "iris.exe", "irismini.exe",
    // Microsoft PowerToys (keyboard remaps live here)
    "powertoys.exe", "powertoys.keyboardmanagerengine.exe", "powertoys.powerlauncher.exe",
    // laptop Fn keys, Caps/Num lock pop-ups and hotkey services
    "fnhotkeycapslknumlk.exe", "fnhotkeyutility.exe", "hotkeyservice.exe", "hkeytsr.exe", "atkosd2.exe",
    "hcontrol.exe", "asusosd.exe", "lenovofnandfunctionkeys.exe", "ideapadhotkeys.exe",
];
const HARDWARE_PREFIXES: &[&str] = &[
    "razer", "rz", "lghub", "logi", "icue", "corsair", "steelseries", "armourycrate", "asus", "nahimic",
    "rtk", "realtek", "voicemeeter", "nvidia broadcast", "powertoys", "syntp", "wacom", "elgato",
    "nzxt", "msi.", "lenovo", "omen", "alienware", "fnhotkey", "legion",
];

// ---------------------------------------------------------------- Network: VPNs and gaming network tools
const NETWORK: &[&str] = &[
    "openvpn-gui.exe", "openvpn.exe", "wireguard.exe", "tailscale-ipn.exe", "tailscaled.exe",
    "zerotier_desktop_ui.exe", "hamachi-2-ui.exe", "rvrvpngui.exe", "cloudflare warp.exe", "warp-svc.exe",
    "windscribe.exe", "pia-client.exe", "hotspotshield.exe", "cyberghost.exe", "exitlag.exe",
    "noping.exe", "wtfast.exe", "gearup booster.exe", "mudfish.exe", "outline-client.exe",
];
const NETWORK_PREFIXES: &[&str] = &[
    "nordvpn", "protonvpn", "expressvpn", "surfshark", "mullvad", "windscribe", "tailscale", "zerotier",
    "exitlag", "pangp", "globalprotect", "anyconnect", "vpnui", "forticlient", "fortitray", "openvpn",
    "zscaler", "cloudflare",
];

// ---------------------------------------------------------------- Accessibility
const ACCESSIBILITY: &[&str] = &[
    "narrator.exe", "magnify.exe", "osk.exe", "nvda.exe", "nvda_slave.exe", "jfw.exe", "atbroker.exe",
    "voiceaccess.exe", "livecaptions.exe", "sapisvr.exe", "zoomtext.exe", "ztlauncher.exe", "dragon.exe",
    "natspeak.exe",
];

// ---------------------------------------------------------------- Streaming and recording
const STREAMING: &[&str] = &[
    "obs64.exe", "obs32.exe", "obs.exe", "obs-ffmpeg-mux.exe", "streamlabs obs.exe", "streamlabs desktop.exe",
    "xsplit.core.exe", "xsplit.broadcaster.exe", "twitchstudio.exe", "medal.exe", "medalencoder.exe",
    "sunshine.exe", "parsecd.exe", "streamer.bot.exe", "camerahub.exe", "4k capture utility.exe",
    "shadowplay.exe", "action.exe", "bandicam.exe", "bdcam.exe", "fraps.exe", "vtube studio.exe",
    // screenshot and clip tools (their hotkeys should keep working in game)
    "sharex.exe", "greenshot.exe", "lightshot.exe", "flameshot.exe", "snagit32.exe", "snippingtool.exe",
];

// ---------------------------------------------------------------- Voice chat
const VOICE_CHAT: &[&str] = &[
    "discord.exe", "discordptb.exe", "discordcanary.exe", "vesktop.exe", "legcord.exe", "armcord.exe",
    "webcord.exe", "ts3client_win64.exe", "ts3client_win32.exe", "teamspeak.exe", "mumble.exe",
    "guilded.exe", "ms-teams.exe", "teams.exe", "zoom.exe", "skype.exe", "element.exe", "revolt.exe",
];

// ---------------------------------------------------------------- Music and media players
const MEDIA: &[&str] = &[
    "spotify.exe", "applemusic.exe", "itunes.exe", "vlc.exe", "foobar2000.exe", "aimp.exe", "musicbee.exe",
    "tidal.exe", "deezer.exe", "amazon music.exe", "youtube music desktop app.exe", "wmplayer.exe",
    "microsoft.media.player.exe", "mpc-hc64.exe", "mpc-hc.exe", "mpc-be64.exe", "potplayermini64.exe",
    "mpv.exe", "winamp.exe", "dopamine.exe", "cider.exe", "soundcloud.exe", "pandora.exe",
];

// ---------------------------------------------------------------- Browsers

/// Chromium browsers: support --restore-last-session, so they can be closed and reopened with tabs.
const CHROMIUM_BROWSERS: &[&str] = &[
    "chrome.exe", "msedge.exe", "brave.exe", "opera.exe", "vivaldi.exe", "chromium.exe", "thorium.exe",
    "supermium.exe", "arc.exe", "yandex.exe", "cent.exe",
];

/// Browsers that would lose tabs when closed, so they are paused instead.
const OTHER_BROWSERS: &[&str] = &[
    "firefox.exe", "librewolf.exe", "waterfox.exe", "floorp.exe", "zen.exe", "palemoon.exe",
    "mullvadbrowser.exe", "basilisk.exe",
];

// ---------------------------------------------------------------- Apps that may hold unsaved work (asked to close like clicking X; paused if they ask to save)
const WORK_APPS: &[&str] = &[
    // Office and writing
    "winword.exe", "excel.exe", "powerpnt.exe", "onenote.exe", "outlook.exe", "olk.exe", "msaccess.exe",
    "mspub.exe", "visio.exe", "wordpad.exe", "notepad.exe", "notepad++.exe", "obsidian.exe", "notion.exe",
    "soffice.exe", "soffice.bin", "acrobat.exe", "acrord32.exe", "thunderbird.exe", "typora.exe",
    "joplin.exe", "logseq.exe",
    // code
    "code.exe", "code - insiders.exe", "cursor.exe", "windsurf.exe", "devenv.exe", "rider64.exe", "idea64.exe",
    "pycharm64.exe", "webstorm64.exe", "clion64.exe", "goland64.exe", "phpstorm64.exe", "rubymine64.exe",
    "datagrip64.exe", "studio64.exe", "sublime_text.exe", "zed.exe", "atom.exe", "kate.exe", "fleet.exe",
    "ssms.exe", "dbeaver.exe", "postman.exe", "insomnia.exe", "github desktop.exe", "githubdesktop.exe",
    "sourcetree.exe", "gitkraken.exe", "fork.exe",
    // creative
    "photoshop.exe", "illustrator.exe", "afterfx.exe", "adobe premiere pro.exe", "indesign.exe",
    "lightroom.exe", "audition.exe", "animate.exe", "blender.exe", "unrealeditor.exe", "ue4editor.exe",
    "unity.exe", "figma.exe", "krita.exe", "inkscape.exe", "audacity.exe", "resolve.exe", "reaper.exe",
    "fl64.exe", "fl.exe", "mspaint.exe", "paintdotnet.exe", "affinity photo 2.exe", "affinity designer 2.exe",
    "clipstudiopaint.exe", "aseprite.exe", "davinci resolve.exe", "capcut.exe", "shotcut.exe",
    "kdenlive.exe", "handbrake.exe", "obs-studio-editor.exe",
    // download managers and torrents (they pick up where they left off, and they eat bandwidth)
    "idman.exe", "jdownloader2.exe", "qbittorrent.exe", "utorrent.exe", "bittorrent.exe", "deluge.exe",
    "transmission-qt.exe", "motrix.exe", "fdm.exe",
];

/// Apps that are paused, never closed, even when closing everything: a terminal may be running a long job,
/// an archive or copy would break halfway, and closing a VM powers it off.
const PAUSE_ONLY_APPS: &[&str] = &[
    // terminals and remote sessions (may be running long jobs)
    "windowsterminal.exe", "wt.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "powershell_ise.exe",
    "putty.exe", "mobaxterm.exe", "winscp.exe", "filezilla.exe", "termius.exe", "tabby.exe", "alacritty.exe",
    "wezterm-gui.exe", "mintty.exe", "bash.exe",
    // archives and copies
    "7zg.exe", "7z.exe", "7zfm.exe", "winrar.exe", "rar.exe", "unrar.exe", "bandizip.exe", "peazip.exe",
    "teracopy.exe", "robocopy.exe", "xcopy.exe", "fastcopy.exe", "aria2c.exe", "yt-dlp.exe",
    // virtual machines (closing would power them off)
    "vmware.exe", "vmware-vmx.exe", "virtualbox.exe", "virtualboxvm.exe", "vboxheadless.exe",
    "vmconnect.exe", "docker desktop.exe",
];
const WORK_APP_PREFIXES: &[&str] = &[
    "godot", "gimp", "ableton", "vegas", "unity hub", "photoshop", "premiere", "cubase", "studio one",
];

// ---------------------------------------------------------------- Script and developer runtimes (paused, never closed)
const RUNTIMES: &[&str] = &[
    "node.exe", "python.exe", "pythonw.exe", "py.exe", "pyw.exe", "java.exe", "javaw.exe", "dotnet.exe",
    "ruby.exe", "rubyw.exe", "php.exe", "perl.exe", "bun.exe", "deno.exe", "cargo.exe", "rustc.exe",
    "msbuild.exe", "git.exe", "wsl.exe", "wslhost.exe", "docker.exe", "make.exe", "cmake.exe", "gradle.exe",
    "mvn.exe", "npm.exe", "ffmpeg.exe", "conda.exe", "jupyter.exe", "jupyter-lab.exe", "r.exe", "rterm.exe",
    "rstudio.exe", "matlab.exe",
];

// ---------------------------------------------------------------- Emulators (a game when they're running one)
const EMULATORS: &[&str] = &[
    "retroarch.exe", "dolphin.exe", "rpcs3.exe", "yuzu.exe", "ryujinx.exe", "suyu.exe", "sudachi.exe",
    "citron.exe", "cemu.exe", "xemu.exe", "vita3k.exe", "desmume.exe", "azahar.exe", "shadps4.exe",
    "flycast.exe", "redream.exe", "mame.exe", "project64.exe", "hd-player.exe", "dnplayer.exe", "memu.exe",
    "nox.exe", "bsnes.exe", "mesen.exe", "ares.exe", "fceux.exe", "visualboyadvance-m.exe", "eden.exe",
];
const EMULATOR_PREFIXES: &[&str] = &[
    "duckstation", "pcsx2", "ppsspp", "snes9x", "xenia", "citra", "melonds", "mgba", "lime3ds",
];

// ---------------------------------------------------------------- Never treated as a game by auto-detection
const NEVER_GAMES: &[&str] = &[
    "mstsc.exe", "msrdc.exe", "vmconnect.exe", "moonlight.exe", "rustdesk.exe", "anydesk.exe", "teamviewer.exe",
    "parsecd.exe", "photos.exe", "microsoft.photos.exe", "video.ui.exe", "msedgewebview2.exe", "lively.exe",
    "rainmeter.exe", "kodi.exe", "plex.exe", "plex htpc.exe", "jellyfinmediaplayer.exe", "stremio.exe",
    "smplayer.exe", "wwahost.exe", "systemsettings.exe", "snippingtool.exe", "screenclippinghost.exe",
    "sharex.exe", "greenshot.exe", "lightshot.exe", "magnify.exe", "screensketch.exe", "clipchamp.exe",
    "qtwebengineprocess.exe", "cefsharp.browsersubprocess.exe", "electron.exe", "unitycrashhandler64.exe",
    "unitycrashhandler32.exe", "crashreportclient.exe", "crashpad_handler.exe",
    // installed through Steam but not games
    "wallpaper32.exe", "wallpaper64.exe", "webwallpaper32.exe", "ui32.exe", "displayfusion.exe",
    "soundpad.exe", "vrmonitor.exe", "vrserver.exe", "vrdashboard.exe", "vrwebhelper.exe", "steamtours.exe",
];
const HELPER_TOKENS: &[&str] = &[
    "crash", "report", "redist", "setup", "install", "uninst", "unins0", "update", "prereq", "webhelper",
    "cefprocess", "cefsub", "subprocess", "bugsplat", "dxsetup", "vcredist", "vc_redist", "dotnetfx",
    "easyanticheat", "eac_", "steamerror", "diagnostic", "error", "patcher", "repair",
];
const INSTALLER_TOKENS: &[&str] = &[
    "setup", "install", "uninst", "unins0", "updat", "patcher",
];

// ---------------------------------------------------------------- Efficiency mode
const LATENCY_SENSITIVE_TOKENS: &[&str] = &[
    // audio processing (efficiency mode could make it crackle)
    "audio", "voicemeeter", "rtk", "realtek", "ravbg", "ravcpl", "nahimic", "wave", "dolby", "dts", "sonic",
    "broadcast", "krisp", "sonar", "voicemod", "fxsound", "boom3d", "maxx", "eartrumpet", "soundswitch",
    // controllers, macros and remapping (input must stay instant)
    "rewasd", "ds4", "dsx", "x360", "joytokey", "autohotkey", "steam input", "hidhide", "vjoy", "keyboardmanager",
    "lghub", "logi", "razer", "rz", "icue", "corsair", "steelseries", "wootility", "glorious",
    // anything drawn over the game
    "overlay", "ingame", "igo",
];

// ---------------------------------------------------------------- Relaunch rules
const NO_RELAUNCH_TOKENS: &[&str] = &[
    "updat", "setup", "install", "uninst", "crash", "report", "helper", "broker", "patcher", "elevat",
];

/// Folders where game stores install games.
const GAME_LIBRARY_MARKERS: &[&str] = &[
    r"\steamapps\common\", r"\epic games\", r"\gog galaxy\games\", r"\gog games\", r"\xboxgames\",
    r"\riot games\", r"\ea games\", r"\origin games\", r"\ubisoft game launcher\games\", r"\rockstar games\",
    r"\amazon games\library\", r"\itch\apps\", r"\hoyoplay\games\", r"\battlestate games\",
    r"\wargaming.net\games\", r"\heroic\", r"\legendary\", r"\bethesda.net launcher\games\",
    r":\games\", r":\steamlibrary\", r":\epicgames\",
];

// ---------------------------------------------------------------- Questions about a name (always pass it in lower case)

pub fn is_critical(n: &str) -> bool {
    // Any copy of PureFrame, whatever its download was called.
    CRITICAL.contains(&n) || n.starts_with("pureframe")
}
pub fn is_windows_extra(n: &str) -> bool {
    WINDOWS_EXTRAS.contains(&n)
}
pub fn is_windows_on_demand(n: &str) -> bool {
    WINDOWS_ON_DEMAND.contains(&n)
}
pub fn is_security(n: &str) -> bool {
    SECURITY.contains(&n) || starts(n, SECURITY_PREFIXES)
}
pub fn is_anti_cheat(n: &str) -> bool {
    ANTI_CHEAT.contains(&n) || has_any(n, ANTI_CHEAT_TOKENS)
}
pub fn is_launcher(n: &str, path: Option<&str>) -> bool {
    LAUNCHERS.contains(&n) || path.is_some_and(|p| has_any(p, LAUNCHER_PATH_MARKERS))
}
pub fn is_monitoring(n: &str) -> bool {
    MONITORING.contains(&n) || starts(n, MONITORING_PREFIXES)
}
pub fn is_hardware(n: &str) -> bool {
    HARDWARE.contains(&n) || starts(n, HARDWARE_PREFIXES)
}
pub fn is_network(n: &str) -> bool {
    NETWORK.contains(&n) || starts(n, NETWORK_PREFIXES) || super::services::is_wireless(n)
}
pub fn is_accessibility(n: &str) -> bool {
    ACCESSIBILITY.contains(&n)
}
pub fn is_streaming(n: &str) -> bool {
    STREAMING.contains(&n)
}
pub fn is_voice_chat(n: &str) -> bool {
    VOICE_CHAT.contains(&n)
}
pub fn is_media(n: &str) -> bool {
    MEDIA.contains(&n)
}
pub fn is_chromium(n: &str) -> bool {
    CHROMIUM_BROWSERS.contains(&n)
}
pub fn is_other_browser(n: &str) -> bool {
    OTHER_BROWSERS.contains(&n)
}
pub fn is_work_app(n: &str) -> bool {
    WORK_APPS.contains(&n) || starts(n, WORK_APP_PREFIXES)
}
pub fn is_pause_only(n: &str) -> bool {
    PAUSE_ONLY_APPS.contains(&n)
}
pub fn is_runtime(n: &str) -> bool {
    RUNTIMES.contains(&n)
}
pub fn is_emulator(n: &str) -> bool {
    EMULATORS.contains(&n) || starts(n, EMULATOR_PREFIXES)
}
pub fn is_never_game(n: &str) -> bool {
    NEVER_GAMES.contains(&n)
}
/// Crash handlers, installers, updaters and similar files that live in game folders.
pub fn looks_like_helper(n: &str) -> bool {
    has_any(n, HELPER_TOKENS) || n.ends_with(".scr")
}
/// Installers and updaters: never ended halfway, paused instead.
pub fn looks_like_installer(n: &str) -> bool {
    has_any(n, INSTALLER_TOKENS)
}
/// Kept tools that can safely run in Windows' efficiency mode during a game: launchers and laptop / fan /
/// RGB control centers. Never audio, input or overlay tools.
pub fn can_run_in_efficiency_mode(c: Category, n: &str) -> bool {
    matches!(c, Category::Launcher | Category::Hardware) && !has_any(n, LATENCY_SENSITIVE_TOKENS)
}
/// Updaters, installers and crash reporters are not reopened after a game.
pub fn should_not_relaunch(n: &str) -> bool {
    has_any(n, NO_RELAUNCH_TOKENS)
}
pub fn is_in_game_library(path: Option<&str>) -> bool {
    path.is_some_and(|p| has_any(p, GAME_LIBRARY_MARKERS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_is_lower_case_or_it_would_never_match() {
        for list in [
            CRITICAL, WINDOWS_EXTRAS, WINDOWS_ON_DEMAND, SECURITY, SECURITY_PREFIXES, ANTI_CHEAT, ANTI_CHEAT_TOKENS, LAUNCHERS, LAUNCHER_PATH_MARKERS,
            MONITORING, MONITORING_PREFIXES, HARDWARE, HARDWARE_PREFIXES, NETWORK, NETWORK_PREFIXES, ACCESSIBILITY, STREAMING,
            VOICE_CHAT, MEDIA, CHROMIUM_BROWSERS, OTHER_BROWSERS, WORK_APPS, WORK_APP_PREFIXES, PAUSE_ONLY_APPS, RUNTIMES, EMULATORS,
            EMULATOR_PREFIXES, NEVER_GAMES, HELPER_TOKENS, INSTALLER_TOKENS, LATENCY_SENSITIVE_TOKENS, NO_RELAUNCH_TOKENS,
            GAME_LIBRARY_MARKERS,
        ] {
            for e in list {
                assert_eq!(*e, e.to_lowercase());
            }
        }
    }
}
