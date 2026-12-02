//! Every Windows setting for search (Sajjad 2026-11-29: «personalize می‌نوشتم ... نمی‌اومد»; 2026-12-02: «هر
//! تنظیماتی در سیستم رو راحت آورد ... با یک کلیک»): every Settings page (ms-settings:), every Windows Security page,
//! the classic Control Panel items, consoles (.msc), System Properties tabs and the deep classic dialogs
//! (Environment Variables, a Sound or Mouse tab, LAN proxy, power buttons...), one row per final page. Each is found
//! by its English and Persian names and the words people type for it. Network adapters come from `netadapt` (one
//! «IP and DNS» row per adapter). Simple on/off settings are changed right in the result (registry; `Mode::DryRun`
//! in tests).
//!
//! Quick Settings things (Wi-Fi, Bluetooth, volume, dark mode...) are not offered as switches in search (Sajjad:
//! «چیزهایی که توی تنظیمات سریع هست نیاز نیست تو سرچ بیاد»): their deeper pages are here instead.
//!
//! The ms-settings: pages here are the ones the Settings app itself lists (its AllSystemSettings files on Windows 11
//! 25H2, checked 2026-12-02); the classic commands were proved with `rtb probe-open` on a hidden desktop.
use crate::settings::{Kind, Mode, Setting};
use crate::util::*;
use serde_json::{Value, json};

macro_rules! p {
    ($uri:expr, $en:expr, $fa:expr, [$($w:expr),*]) => {
        Setting { id: $uri, en: $en, fa: $fa, words: &[$($w),*], uri: $uri, kind: Kind::Link, admin: false }
    };
}

macro_rules! t {
    ($id:expr, $en:expr, $fa:expr, [$($w:expr),*], $uri:expr) => {
        Setting { id: $id, en: $en, fa: $fa, words: &[$($w),*], uri: $uri, kind: Kind::Toggle, admin: false }
    };
}

/// A classic tool or dialog: names (a `Setting`), the program and arguments that open it, and the page it lands on.
pub struct Tool {
    pub s: Setting,
    /// program (System32 name, a full path, `shell:` folder or a %VAR% folder)
    pub file: &'static str,
    /// its arguments (%VAR% expanded)
    pub args: &'static str,
    /// "open", or "runas" (asks for admin rights)
    pub verb: &'static str,
    /// where it lands (the row's second line)
    pub opens: &'static str,
}

/// A tool that opens with the user's own rights (some ask for admin rights themselves; `opens` says so).
macro_rules! r {
    ($id:expr, $en:expr, $fa:expr, [$($w:expr),*], $file:expr, $args:expr, $opens:expr) => {
        Tool { s: Setting { id: $id, en: $en, fa: $fa, words: &[$($w),*], uri: $id, kind: Kind::Link, admin: false }, file: $file, args: $args, verb: "open", opens: $opens }
    };
}

/// A tool started as administrator (UAC asks first).
macro_rules! ra {
    ($id:expr, $en:expr, $fa:expr, [$($w:expr),*], $file:expr, $args:expr, $opens:expr) => {
        Tool { s: Setting { id: $id, en: $en, fa: $fa, words: &[$($w),*], uri: $id, kind: Kind::Link, admin: true }, file: $file, args: $args, verb: "runas", opens: $opens }
    };
}

/// Settings pages (ms-settings:) and Windows Security pages (windowsdefender:). The id is the address.
pub const PAGES: &[Setting] = &[
    // System
    p!("ms-settings:system", "System", "سیستم", ["system settings", "تنظیمات سیستم"]),
    p!("ms-settings:display", "Display", "نمایشگر", ["screen", "monitor", "display settings", "resolution", "scale", "brightness", "multiple displays", "second monitor", "صفحه نمایش", "مانیتور", "رزولوشن", "وضوح", "روشنایی", "تنظیمات نمایشگر", "مانیتور دوم"]),
    p!("ms-settings:display-advanced", "Advanced display", "نمایشگر پیشرفته", ["refresh rate", "hz", "hertz", "144hz", "display information", "نرخ تازه‌سازی", "هرتز"]),
    p!("ms-settings:display-advancedgraphics", "Graphics", "گرافیک", ["gpu", "graphics card", "gpu per app", "high performance gpu", "کارت گرافیک", "جی پی یو", "گرافیک برنامه‌ها"]),
    p!("ms-settings:display-advancedgraphics-default", "Default graphics settings", "تنظیمات پیش‌فرض گرافیک", ["hardware accelerated gpu scheduling", "gpu scheduling", "hags", "variable refresh rate", "vrr", "auto hdr", "optimizations for windowed games", "زمان‌بندی جی پی یو"]),
    p!("ms-settings:display-hdr", "HDR", "HDR", ["hdr", "high dynamic range", "hdr video", "اچ دی آر"]),
    p!("ms-settings:screenrotation", "Display orientation", "چرخش صفحه", ["rotate screen", "screen rotation", "orientation", "portrait", "landscape", "چرخاندن صفحه", "عمودی", "افقی"]),
    p!("ms-settings:nightlight", "Night light", "نور شب", ["blue light", "warm", "night", "شب", "نور آبی"]),
    p!("ms-settings:sound", "Sound", "صدا", ["audio", "speaker", "speakers", "headphones", "volume", "output", "input", "صوت", "بلندگو", "هدفون", "میزان صدا", "خروجی صدا", "ورودی صدا"]),
    p!("ms-settings:sound-devices", "Sound devices", "دستگاه‌های صوتی", ["audio devices", "all sound devices", "disable audio device", "دستگاه صوتی"]),
    p!("ms-settings:sound-defaultoutputproperties", "Speaker properties", "ویژگی‌های بلندگو", ["output properties", "spatial sound", "audio enhancements", "enhance audio", "balance", "left right", "mono", "صدای فضایی", "بالانس", "تقویت صدا"]),
    p!("ms-settings:sound-defaultinputproperties", "Microphone properties", "ویژگی‌های میکروفون", ["input properties", "input volume", "mic level", "mic volume", "microphone volume", "mic boost", "test microphone", "صدای میکروفون", "میزان میکروفون", "تست میکروفون"]),
    p!("ms-settings:apps-volume", "Volume mixer", "میکسر صدا", ["mixer", "app volume", "volume per app", "صدای برنامه‌ها"]),
    p!("ms-settings:notifications", "Notifications", "اعلان‌ها", ["notification", "alerts", "toast", "اعلان", "نوتیفیکیشن"]),
    p!("ms-settings:quiethours", "Do not disturb", "مزاحم نشوید", ["dnd", "focus assist", "silence notifications", "قطع اعلان"]),
    p!("ms-settings:focus", "Focus", "تمرکز", ["focus session", "pomodoro", "جلسه تمرکز"]),
    p!("ms-settings:powersleep", "Power and battery", "نیرو و باتری", ["power", "sleep", "screen off", "battery", "power mode", "lid", "انرژی", "باتری", "خواب", "خاموشی صفحه", "حالت انرژی"]),
    p!("ms-settings:batterysaver", "Energy saver", "صرفه‌جویی انرژی", ["battery saver", "saver", "صرفه جویی باتری", "ذخیره باتری"]),
    p!("ms-settings:batterysaver-usagedetails", "Battery usage", "مصرف باتری", ["battery usage per app", "battery use", "what uses battery", "مصرف باتری برنامه‌ها"]),
    p!("ms-settings:energyrecommendations", "Energy recommendations", "پیشنهادهای انرژی", ["energy efficiency", "power recommendations", "پیشنهاد صرفه‌جویی"]),
    p!("ms-settings:storagesense", "Storage", "فضای ذخیره‌سازی", ["disk", "disk space", "free space", "temp files", "دیسک", "فضا", "حافظه", "فایل‌های موقت"]),
    p!("ms-settings:storagepolicies", "Storage Sense", "حسگر ذخیره‌سازی", ["storage sense", "auto cleanup", "automatic cleanup", "empty recycle bin automatically", "پاکسازی خودکار", "خالی کردن سطل بازیافت"]),
    p!("ms-settings:storagerecommendations", "Cleanup recommendations", "پیشنهادهای پاکسازی", ["cleanup", "clean up", "free up space", "large files", "unused apps", "پاکسازی", "آزاد کردن فضا", "فایل‌های بزرگ"]),
    p!("ms-settings:disksandvolumes", "Disks and volumes", "دیسک‌ها و درایوها", ["drive", "partition", "volume", "drive letter", "درایو", "پارتیشن", "حرف درایو"]),
    p!("ms-settings:savelocations", "Where new content is saved", "محل ذخیره محتوای جدید", ["save location", "default drive", "محل ذخیره"]),
    p!("ms-settings:crossdevice", "Nearby sharing", "اشتراک‌گذاری نزدیک", ["share", "nearby", "اشتراک"]),
    p!("ms-settings:multitasking", "Multitasking", "چندوظیفگی", ["snap", "snap windows", "alt tab", "virtual desktops", "title bar shake", "چند وظیفه", "چسباندن پنجره", "دسکتاپ مجازی"]),
    p!("ms-settings:activation", "Activation", "فعال‌سازی", ["activate", "product key", "license", "change product key", "فعالسازی", "لایسنس", "کلید محصول"]),
    p!("ms-settings:troubleshoot", "Troubleshoot", "عیب‌یابی", ["fix", "problem", "repair", "troubleshooter", "troubleshooters", "other troubleshooters", "رفع مشکل", "عیب یابی"]),
    p!("ms-settings:recovery", "Recovery", "بازیابی", ["reset", "reset this pc", "advanced startup", "go back", "uefi", "bios", "boot menu", "ریست", "بازنشانی", "راه‌اندازی پیشرفته", "بایوس"]),
    p!("ms-settings:project", "Projecting to this PC", "نمایش روی این رایانه", ["miracast", "wireless display", "نمایش بی‌سیم"]),
    p!("ms-settings:remotedesktop", "Remote Desktop", "دسک‌تاپ از راه دور", ["rdp", "remote", "enable remote desktop", "ریموت", "از راه دور"]),
    p!("ms-settings:clipboard", "Clipboard", "کلیپ‌بورد", ["copy paste", "clipboard history", "کپی", "کلیپبورد"]),
    p!("ms-settings:systemcomponents", "System components", "اجزای سیستم", ["system apps", "built-in apps", "برنامه‌های سیستمی"]),
    p!("ms-settings:presence", "Presence sensing", "حس حضور", ["presence", "wake on approach", "lock on leave", "حضور"]),
    p!("ms-settings:recall", "Recall and snapshots", "Recall و عکس‌های لحظه‌ای", ["recall", "snapshots", "ریکال"]),
    p!("ms-settings:aicomponents", "AI components", "اجزای هوش مصنوعی", ["ai", "هوش مصنوعی"]),
    p!("ms-settings:about", "About", "درباره این رایانه", ["about this pc", "pc name", "rename pc", "specs", "device specifications", "ram", "windows edition", "مشخصات", "نام رایانه", "مشخصات سیستم", "سیستم"]),
    // Bluetooth and devices
    p!("ms-settings:bluetooth", "Bluetooth and devices", "بلوتوث و دستگاه‌ها", ["bluetooth", "pair", "devices", "add device", "بلوتوث", "دستگاه", "جفت کردن"]),
    p!("ms-settings:connecteddevices", "Devices", "دستگاه‌ها", ["device", "connected devices", "دستگاه‌های متصل"]),
    p!("ms-settings:printers", "Printers and scanners", "چاپگرها و اسکنرها", ["printer", "scanner", "print", "add printer", "پرینتر", "اسکنر", "چاپ", "چاپگر"]),
    p!("ms-settings:mobile-devices", "Mobile devices", "دستگاه‌های همراه", ["phone", "phone link", "android", "گوشی", "موبایل"]),
    p!("ms-settings:camera", "Cameras", "دوربین‌ها", ["webcam", "camera", "وبکم", "دوربین"]),
    p!("ms-settings:mousetouchpad", "Mouse", "ماوس", ["mouse", "pointer speed", "scroll", "cursor speed", "left handed", "primary button", "موس", "سرعت نشانگر", "اسکرول"]),
    p!("ms-settings:devices-touchpad", "Touchpad", "تاچ‌پد", ["trackpad", "gestures", "three finger", "tap to click", "تاچپد", "حرکات لمسی"]),
    p!("ms-settings:devices-touch", "Touch", "لمس", ["touch screen", "touch gestures", "صفحه لمسی"]),
    p!("ms-settings:pen", "Pen and Windows Ink", "قلم", ["stylus", "ink", "قلم نوری"]),
    p!("ms-settings:wheel", "Wheel", "چرخ", ["surface dial", "dial"]),
    p!("ms-settings:autoplay", "AutoPlay", "پخش خودکار", ["autorun", "usb drive", "اجرای خودکار"]),
    p!("ms-settings:usb", "USB", "یو‌اس‌بی", ["usb", "یو اس بی", "فلش"]),
    // Network and internet
    p!("ms-settings:network-status", "Network and internet", "شبکه و اینترنت", ["network", "internet", "connection", "network status", "شبکه", "اینترنت", "اتصال"]),
    p!("ms-settings:network-wifi", "Wi-Fi", "وای‌فای", ["wifi", "wireless", "wlan", "random hardware address", "mac address", "وایفای", "بی‌سیم", "مک آدرس"]),
    p!("ms-settings:network-wifisettings", "Known networks", "شبکه‌های شناخته‌شده", ["saved networks", "forget network", "manage known networks", "wifi password", "شبکه‌های ذخیره‌شده", "فراموش کردن شبکه", "رمز وای فای"]),
    p!("ms-settings:network-ethernet", "Ethernet", "اترنت", ["lan", "cable", "wired", "metered connection", "کابل شبکه", "شبکه سیمی"]),
    p!("ms-settings:network-vpn", "VPN", "وی‌پی‌ان", ["vpn", "add vpn", "فیلترشکن", "وی پی ان"]),
    p!("ms-settings:network-mobilehotspot", "Mobile hotspot", "نقطه اتصال تلفن همراه", ["hotspot", "tethering", "share internet", "هات اسپات", "اشتراک اینترنت"]),
    p!("ms-settings:network-cellular", "Cellular", "داده همراه", ["cellular", "mobile data", "lte", "sim", "esim", "سیم کارت", "اینترنت همراه"]),
    p!("ms-settings:network-airplanemode", "Airplane mode", "حالت هواپیما", ["flight mode", "airplane", "حالت پرواز", "پرواز"]),
    p!("ms-settings:network-proxy", "Proxy", "پروکسی", ["proxy server", "proxy settings", "pac", "setup script", "پراکسی", "پروکسی سرور"]),
    p!("ms-settings:network-dialup", "Dial-up", "شماره‌گیری", ["dial up", "modem", "pppoe", "broadband", "مودم"]),
    p!("ms-settings:network-advancedsettings", "Advanced network settings", "تنظیمات پیشرفته شبکه", ["adapter", "network adapter", "disable adapter", "dns", "ip address", "network reset", "reset network", "آداپتور", "دی ان اس", "آی پی", "بازنشانی شبکه", "ریست شبکه"]),
    p!("ms-settings:network-advancedsharing", "Advanced sharing settings", "تنظیمات پیشرفته اشتراک‌گذاری", ["network discovery", "file and printer sharing", "public folder sharing", "password protected sharing", "sharing settings", "اشتراک فایل", "کشف شبکه", "اشتراک گذاری پیشرفته", "اشتراک گذاری فایل"]),
    p!("ms-settings:datausage", "Data usage", "مصرف داده", ["data limit", "metered", "traffic", "حجم مصرفی", "مصرف اینترنت"]),
    // Personalization (the desktop's right-click "Personalize")
    p!("ms-settings:personalization", "Personalization", "شخصی‌سازی", ["personalize", "personalise", "customize", "customise", "look", "appearance", "شخصی سازی", "ظاهر"]),
    p!("ms-settings:personalization-background", "Background", "پس‌زمینه", ["wallpaper", "desktop background", "slideshow", "picture", "desktop picture", "والپیپر", "تصویر زمینه", "پس زمینه", "پس‌زمینه دسکتاپ", "اسلایدشو", "عکس پس زمینه"]),
    p!("ms-settings:colors", "Colors", "رنگ‌ها", ["color", "colour", "colours", "accent color", "dark mode", "light mode", "transparency", "رنگ", "رنگ تاکیدی", "حالت تاریک", "حالت روشن", "شفافیت"]),
    p!("ms-settings:themes", "Themes", "تم‌ها", ["theme", "desktop icons", "desktop icon settings", "this pc on desktop", "recycle bin icon", "تم", "پوسته", "آیکون‌های دسکتاپ"]),
    p!("ms-settings:lockscreen", "Lock screen", "صفحه قفل", ["lock screen picture", "screen saver", "screensaver", "قفل صفحه", "محافظ صفحه"]),
    p!("ms-settings:personalization-lighting", "Dynamic Lighting", "نورپردازی پویا", ["rgb", "lighting", "keyboard light", "نور کیبورد", "آر جی بی"]),
    p!("ms-settings:personalization-textinput", "Text input", "ورودی متن", ["touch keyboard", "emoji panel", "touch keyboard theme", "صفحه‌کلید لمسی"]),
    p!("ms-settings:personalization-start", "Start", "شروع", ["start menu", "recommended", "منوی شروع", "استارت"]),
    p!("ms-settings:personalization-start-places", "Folders on Start", "پوشه‌های کنار دکمه روشن‌خاموش", ["start folders", "پوشه‌های استارت"]),
    p!("ms-settings:taskbar", "Taskbar", "نوار وظیفه", ["taskbar settings", "tray", "system tray", "notification area", "taskbar alignment", "tray icons", "تسکبار", "سینی سیستم", "آیکون‌های سینی"]),
    p!("ms-settings:fonts", "Fonts", "فونت‌ها", ["font", "typeface", "install font", "قلم", "فونت", "نصب فونت"]),
    p!("ms-settings:deviceusage", "Device usage", "نحوه استفاده از دستگاه", ["usage", "استفاده"]),
    // Apps
    p!("ms-settings:appsfeatures", "Installed apps", "برنامه‌های نصب‌شده", ["uninstall", "remove app", "apps and features", "programs", "حذف برنامه", "برنامه‌ها", "نرم افزارها", "حذف نرم افزار"]),
    p!("ms-settings:advanced-apps", "Advanced app settings", "تنظیمات پیشرفته برنامه‌ها", ["app install source", "archive apps", "app execution aliases", "منبع نصب برنامه"]),
    p!("ms-settings:defaultapps", "Default apps", "برنامه‌های پیش‌فرض", ["default browser", "open with", "file association", "default", "default program", "مرورگر پیش فرض", "باز کردن با", "پیش فرض"]),
    p!("ms-settings:optionalfeatures", "Optional features", "ویژگی‌های اختیاری", ["features", "add feature", "add optional feature", "ویژگی‌ها"]),
    p!("ms-settings:appsforwebsites", "Apps for websites", "برنامه‌ها برای وب‌سایت‌ها", ["websites", "وب‌سایت"]),
    p!("ms-settings:videoplayback", "Video playback", "پخش ویدیو", ["video", "ویدئو", "ویدیو"]),
    p!("ms-settings:startupapps", "Startup apps", "برنامه‌های راه‌اندازی", ["startup", "start at sign in", "autostart", "run at startup", "disable startup", "استارتاپ", "اجرای خودکار", "برنامه‌های شروع"]),
    p!("ms-settings:maps", "Offline maps", "نقشه‌های آفلاین", ["maps", "نقشه"]),
    // Accounts
    p!("ms-settings:accounts", "Accounts", "حساب‌ها", ["account", "user", "حساب", "کاربر", "اکانت"]),
    p!("ms-settings:yourinfo", "Your info", "اطلاعات شما", ["profile picture", "account picture", "microsoft account", "local account", "عکس حساب"]),
    p!("ms-settings:emailandaccounts", "Email and accounts", "ایمیل و حساب‌ها", ["email", "mail", "ایمیل"]),
    p!("ms-settings:signinoptions", "Sign-in options", "گزینه‌های ورود", ["password", "change password", "pin", "windows hello", "fingerprint", "face", "رمز", "پسورد", "رمز عبور", "تغییر رمز", "اثر انگشت", "پین"]),
    p!("ms-settings:signinoptions-launchpinenrollment", "Set up or change PIN", "تنظیم یا تغییر پین", ["change pin", "set up pin", "windows hello pin", "تغییر پین"]),
    p!("ms-settings:signinoptions-launchfingerprintenrollment", "Set up fingerprint", "تنظیم اثر انگشت", ["add fingerprint", "fingerprint setup", "افزودن اثر انگشت"]),
    p!("ms-settings:signinoptions-launchfaceenrollment", "Set up face recognition", "تنظیم تشخیص چهره", ["face recognition", "windows hello face", "تشخیص چهره"]),
    p!("ms-settings:signinoptions-dynamiclock", "Dynamic lock", "قفل پویا", ["dynamic lock", "lock when away", "قفل خودکار"]),
    p!("ms-settings:savedpasskeys", "Passkeys", "کلیدهای عبور", ["passkey", "پسکی"]),
    p!("ms-settings:family-group", "Family", "خانواده", ["family", "parental", "کنترل والدین"]),
    p!("ms-settings:otherusers", "Other users", "کاربران دیگر", ["add user", "new user", "guest", "remove user", "افزودن کاربر", "کاربر جدید", "حذف کاربر"]),
    p!("ms-settings:assignedaccess", "Kiosk", "کیوسک", ["kiosk", "assigned access"]),
    p!("ms-settings:backup", "Windows backup", "پشتیبان‌گیری ویندوز", ["backup", "onedrive", "بکاپ", "پشتیبان"]),
    p!("ms-settings:workplace", "Access work or school", "دسترسی به کار یا مدرسه", ["work", "school", "domain", "دامنه"]),
    // Time and language
    p!("ms-settings:dateandtime", "Date and time", "تاریخ و ساعت", ["date", "time", "clock", "time zone", "timezone", "sync time", "set time automatically", "تاریخ", "ساعت", "منطقه زمانی", "زمان"]),
    p!("ms-settings:regionlanguage", "Language and region", "زبان و منطقه", ["language", "region", "display language", "keyboard layout", "add keyboard", "add language", "persian", "farsi", "زبان", "منطقه", "کیبورد", "صفحه کلید", "فارسی", "زبان کیبورد", "اضافه کردن زبان"]),
    p!("ms-settings:regionformatting", "Regional format", "قالب منطقه‌ای", ["date format", "time format", "number format", "first day of week", "calendar format", "قالب تاریخ", "فرمت تاریخ", "اولین روز هفته", "فرمت ساعت"]),
    p!("ms-settings:keyboard-advanced", "Advanced keyboard settings", "تنظیمات پیشرفته صفحه‌کلید", ["input method", "language bar", "override input method", "different input method for each app", "نوار زبان", "روش ورودی"]),
    p!("ms-settings:typing", "Typing", "تایپ", ["autocorrect", "spelling", "text suggestions", "تصحیح خودکار", "املا"]),
    p!("ms-settings:speech", "Speech", "گفتار", ["voice", "voice typing", "تایپ صوتی", "صدا به متن"]),
    // Gaming
    p!("ms-settings:gaming-gamebar", "Game Bar", "نوار بازی", ["xbox game bar", "game bar", "گیم بار"]),
    p!("ms-settings:gaming-gamedvr", "Captures", "ضبط‌ها", ["record", "screen record", "capture", "ضبط صفحه", "فیلمبرداری از صفحه"]),
    p!("ms-settings:gaming-gamemode", "Game Mode", "حالت بازی", ["gaming", "game", "games", "بازی", "گیم"]),
    // Accessibility
    p!("ms-settings:easeofaccess", "Accessibility", "دسترسی‌پذیری", ["ease of access", "دسترس پذیری"]),
    p!("ms-settings:easeofaccess-display", "Text size", "اندازه متن", ["font size", "bigger text", "larger text", "اندازه فونت", "بزرگ کردن متن"]),
    p!("ms-settings:easeofaccess-visualeffects", "Visual effects", "جلوه‌های بصری", ["animation effects", "animations", "scrollbars", "always show scrollbars", "انیمیشن", "جلوه‌ها"]),
    p!("ms-settings:easeofaccess-mousepointer", "Mouse pointer and touch", "نشانگر ماوس و لمس", ["pointer size", "cursor size", "pointer color", "اندازه نشانگر", "رنگ نشانگر"]),
    p!("ms-settings:easeofaccess-cursor", "Text cursor", "مکان‌نمای متن", ["caret", "cursor thickness", "text cursor indicator", "مکان نما"]),
    p!("ms-settings:easeofaccess-magnifier", "Magnifier", "ذره‌بین", ["zoom", "magnify", "ذره بین", "بزرگنمایی"]),
    p!("ms-settings:easeofaccess-colorfilter", "Color filters", "فیلترهای رنگ", ["color blind", "grayscale", "invert colors", "کوررنگی", "سیاه و سفید"]),
    p!("ms-settings:easeofaccess-highcontrast", "Contrast themes", "تم‌های کنتراست", ["high contrast", "contrast", "کنتراست بالا"]),
    p!("ms-settings:easeofaccess-narrator", "Narrator", "راوی", ["screen reader", "صفحه خوان"]),
    p!("ms-settings:easeofaccess-audio", "Audio accessibility", "صدا در دسترسی‌پذیری", ["mono audio", "flash screen for notifications", "صدای مونو"]),
    p!("ms-settings:easeofaccess-hearingaids", "Hearing devices", "دستگاه‌های شنوایی", ["hearing aid", "سمعک"]),
    p!("ms-settings:easeofaccess-closedcaptioning", "Captions", "زیرنویس", ["subtitles", "live captions", "زیرنویس زنده"]),
    p!("ms-settings:easeofaccess-keyboard", "Accessibility keyboard", "صفحه‌کلید در دسترسی‌پذیری", ["sticky keys", "filter keys", "toggle keys", "on-screen keyboard", "print screen key", "کلیدهای چسبنده", "صفحه کلید روی صفحه", "کلید پرینت اسکرین"]),
    p!("ms-settings:easeofaccess-mouse", "Mouse keys", "کلیدهای ماوس", ["mouse keys", "numpad mouse"]),
    p!("ms-settings:easeofaccess-eyecontrol", "Eye control", "کنترل با چشم", ["eye tracker", "eye tracking", "ردیابی چشم"]),
    p!("ms-settings:easeofaccess-speechrecognition", "Voice access", "دسترسی صوتی", ["voice control", "speech recognition", "تشخیص گفتار"]),
    // Privacy and security
    p!("ms-settings:privacy", "Privacy and security", "حریم خصوصی و امنیت", ["privacy", "permissions", "app permissions", "حریم خصوصی", "امنیت", "مجوزها"]),
    p!("ms-settings:windowsdefender", "Windows Security", "امنیت ویندوز", ["defender", "antivirus", "virus", "security", "ویروس", "آنتی ویروس", "دیفندر"]),
    p!("ms-settings:findmydevice", "Find my device", "یافتن دستگاه من", ["lost", "track", "پیدا کردن دستگاه"]),
    p!("ms-settings:deviceencryption", "Device encryption", "رمزگذاری دستگاه", ["encrypt", "device encryption", "رمزنگاری"]),
    p!("ms-settings:developers", "For developers", "برای توسعه‌دهندگان", ["developer mode", "dev mode", "sudo", "end task in taskbar", "long paths", "حالت توسعه‌دهنده", "برنامه نویس"]),
    p!("ms-settings:privacy-location", "Location", "مکان", ["gps", "location services", "موقعیت مکانی", "لوکیشن"]),
    p!("ms-settings:privacy-webcam", "Camera permissions", "دسترسی دوربین", ["camera access", "webcam access", "اجازه دوربین"]),
    p!("ms-settings:privacy-microphone", "Microphone permissions", "دسترسی میکروفون", ["microphone", "mic", "microphone access", "میکروفون", "میک", "اجازه میکروفون"]),
    p!("ms-settings:privacy-voiceactivation", "Voice activation", "فعال‌سازی صوتی", ["voice activation", "wake word", "فعالسازی با صدا"]),
    p!("ms-settings:privacy-notifications", "Notification access", "دسترسی به اعلان‌ها", ["notification permissions", "اجازه اعلان"]),
    p!("ms-settings:privacy-accountinfo", "Account info access", "دسترسی به اطلاعات حساب", ["account info permission"]),
    p!("ms-settings:privacy-contacts", "Contacts access", "دسترسی به مخاطبین", ["contacts permission", "مخاطبین"]),
    p!("ms-settings:privacy-calendar", "Calendar access", "دسترسی به تقویم", ["calendar permission"]),
    p!("ms-settings:privacy-phonecalls", "Phone calls access", "دسترسی به تماس‌ها", ["phone calls permission"]),
    p!("ms-settings:privacy-callhistory", "Call history access", "دسترسی به تاریخچه تماس", ["call history permission"]),
    p!("ms-settings:privacy-email", "Email access", "دسترسی به ایمیل", ["email permission"]),
    p!("ms-settings:privacy-tasks", "Tasks access", "دسترسی به کارها", ["tasks permission"]),
    p!("ms-settings:privacy-messaging", "Messaging access", "دسترسی به پیام‌ها", ["sms", "messaging permission", "پیامک"]),
    p!("ms-settings:privacy-radios", "Radios access", "دسترسی به رادیوها", ["radios permission", "bluetooth permission"]),
    p!("ms-settings:privacy-customdevices", "Other devices access", "دسترسی به دستگاه‌های دیگر", ["other devices permission"]),
    p!("ms-settings:privacy-appdiagnostics", "App diagnostics access", "دسترسی به عیب‌یابی برنامه‌ها", ["app diagnostics"]),
    p!("ms-settings:privacy-automaticfiledownloads", "Automatic file downloads", "دانلود خودکار فایل‌ها", ["automatic downloads", "دانلود خودکار"]),
    p!("ms-settings:privacy-documents", "Documents access", "دسترسی به اسناد", ["documents permission"]),
    p!("ms-settings:privacy-downloadsfolder", "Downloads folder access", "دسترسی به پوشه دانلودها", ["downloads permission"]),
    p!("ms-settings:privacy-musiclibrary", "Music library access", "دسترسی به موسیقی", ["music permission"]),
    p!("ms-settings:privacy-pictures", "Pictures access", "دسترسی به تصاویر", ["pictures permission", "photos permission"]),
    p!("ms-settings:privacy-videos", "Videos access", "دسترسی به ویدیوها", ["videos permission"]),
    p!("ms-settings:privacy-broadfilesystemaccess", "File system access", "دسترسی به فایل‌ها", ["file system permission"]),
    p!("ms-settings:privacy-graphicscaptureprogrammatic", "Screenshots and screen recording access", "دسترسی به اسکرین‌شات", ["screenshot permission", "screen capture permission", "اسکرین شات"]),
    p!("ms-settings:privacy-eyetracker", "Eye tracker access", "دسترسی به ردیاب چشم", ["eye tracker permission"]),
    p!("ms-settings:privacy-motion", "Motion access", "دسترسی به حرکت", ["motion permission"]),
    p!("ms-settings:privacy-presencesensing", "Presence sensing access", "دسترسی به حس حضور", ["presence permission"]),
    p!("ms-settings:privacy-speech", "Online speech recognition", "تشخیص گفتار آنلاین", ["online speech", "speech privacy"]),
    p!("ms-settings:privacy-speechtyping", "Inking and typing personalization", "شخصی‌سازی نوشتن و تایپ", ["typing personalization", "inking"]),
    p!("ms-settings:privacy-systemaimodels", "Text and image generation", "تولید متن و تصویر", ["generative ai", "ai models", "هوش مصنوعی مولد"]),
    p!("ms-settings:privacy-general", "General privacy", "حریم خصوصی عمومی", ["advertising id", "tracking", "شناسه تبلیغات"]),
    p!("ms-settings:privacy-feedback", "Diagnostics and feedback", "عیب‌یابی و بازخورد", ["telemetry", "diagnostic data", "feedback", "feedback frequency", "بازخورد", "داده‌های عیب‌یابی", "تله متری"]),
    p!("ms-settings:privacy-activityhistory", "Activity history", "تاریخچه فعالیت", ["history", "timeline", "تاریخچه"]),
    p!("ms-settings:search", "Search", "جستجو", ["search settings", "search highlights", "تنظیمات جستجو"]),
    p!("ms-settings:search-permissions", "Search permissions", "مجوزهای جستجو", ["safe search", "search history", "cloud content search", "جستجوی امن"]),
    p!("ms-settings:cortana-windowssearch", "Searching Windows", "جستجو در ویندوز", ["indexing", "index", "search index", "enhanced search", "ایندکس", "فهرست‌بندی"]),
    // Windows Update
    p!("ms-settings:windowsupdate", "Windows Update", "به‌روزرسانی ویندوز", ["update", "updates", "check for updates", "آپدیت", "بروزرسانی", "به روز رسانی", "آپدیت ویندوز"]),
    p!("ms-settings:windowsupdate-history", "Update history", "تاریخچه به‌روزرسانی", ["installed updates", "تاریخچه آپدیت"]),
    p!("ms-settings:windowsupdate-uninstallupdates", "Remove installed updates", "حذف به‌روزرسانی‌ها", ["uninstall update", "uninstall updates", "remove update", "kb", "حذف آپدیت"]),
    p!("ms-settings:windowsupdate-options", "Advanced update options", "گزینه‌های پیشرفته به‌روزرسانی", ["pause updates", "update other microsoft products", "توقف آپدیت"]),
    p!("ms-settings:windowsupdate-activehours", "Active hours", "ساعات فعال", ["active hours", "ساعت فعال"]),
    p!("ms-settings:windowsupdate-restartoptions", "Restart options", "گزینه‌های راه‌اندازی دوباره", ["scheduled restart", "restart notifications", "ری استارت آپدیت"]),
    p!("ms-settings:windowsupdate-optionalupdates", "Optional updates", "به‌روزرسانی‌های اختیاری", ["driver updates", "drivers", "آپدیت درایور", "درایور"]),
    p!("ms-settings:delivery-optimization", "Delivery Optimization", "بهینه‌سازی تحویل", ["download from other pcs", "update bandwidth", "limit update bandwidth", "پهنای باند آپدیت"]),
    p!("ms-settings:windowsinsider", "Windows Insider Program", "برنامه Windows Insider", ["insider", "preview builds", "اینسایدر"]),
    // Windows Security (its own app)
    p!("windowsdefender://threat", "Virus and threat protection", "محافظت در برابر ویروس و تهدید", ["virus scan", "scan", "quick scan", "full scan", "offline scan", "antivirus scan", "اسکن ویروس", "ویروس یابی", "اسکن"]),
    p!("windowsdefender://threatsettings", "Virus protection settings", "تنظیمات محافظت در برابر ویروس", ["real-time protection", "realtime protection", "exclusions", "add exclusion", "tamper protection", "controlled folder access", "ransomware", "turn off defender", "محافظت بلادرنگ", "استثنا", "خاموش کردن دیفندر", "باج افزار"]),
    p!("windowsdefender://history", "Protection history", "تاریخچه محافظت", ["quarantine", "threat history", "blocked file", "قرنطینه"]),
    p!("windowsdefender://network", "Firewall and network protection", "فایروال و محافظت شبکه", ["firewall status", "turn off firewall", "دیوار آتش", "خاموش کردن فایروال"]),
    p!("windowsdefender://appbrowser", "App and browser control", "کنترل برنامه و مرورگر", ["smartscreen", "smart app control", "exploit protection", "اسمارت اسکرین"]),
    p!("windowsdefender://account", "Account protection", "محافظت از حساب", ["account protection"]),
    p!("windowsdefender://devicesecurity", "Device security", "امنیت دستگاه", ["core isolation", "memory integrity", "security processor", "secure boot", "ایزوله‌سازی هسته", "یکپارچگی حافظه", "بوت امن"]),
    p!("windowsdefender://perfhealth", "Device performance and health", "کارایی و سلامت دستگاه", ["health report", "گزارش سلامت"]),
    p!("windowsdefender://family", "Family options", "گزینه‌های خانواده", ["family options"]),
];

/// Classic tools and dialogs, each opened at its final page. Commands proved by `rtb probe-open` (hidden desktop)
/// unless they elevate or open in Explorer / Settings (then only their command line is checked).
pub const TOOLS: &[Tool] = &[
    // System Properties and what hangs off it
    r!("run:sysdm.cpl", "System properties", "ویژگی‌های سیستم", ["sysdm", "sysdm.cpl", "advanced system settings", "تنظیمات پیشرفته سیستم"], "control.exe", "sysdm.cpl", "System Properties"),
    r!("run:envvars", "Environment variables", "متغیرهای محیطی", ["environment variable", "system variables", "user variables", "env", "env vars", "path", "path variable", "edit path", "add to path", "java_home", "متغیرهای سیستم", "متغیر سیستمی", "متغیر محیطی", "متغیر سیستم", "پث", "اضافه کردن به path"], "rundll32.exe", "sysdm.cpl,EditEnvironmentVariables", "Environment Variables dialog (system variables need admin: use the admin row)"),
    ra!("run:envvars-admin", "Environment variables as admin", "متغیرهای محیطی با دسترسی مدیر", ["edit system variables", "admin", "as administrator", "elevated", "ادمین", "مدیر"], "rundll32.exe", "sysdm.cpl,EditEnvironmentVariables", "Environment Variables dialog as administrator (asks for admin rights)"),
    r!("run:sys-name", "Computer name", "نام رایانه", ["rename computer", "rename pc", "workgroup", "join domain", "domain", "computer description", "hostname", "تغییر نام کامپیوتر", "نام کامپیوتر", "ورک گروپ", "دامین"], "SystemPropertiesComputerName.exe", "", "System Properties › Computer Name (asks for admin rights)"),
    r!("run:sys-hardware", "Device installation settings", "تنظیمات نصب دستگاه", ["automatic driver download", "device installation", "driver download", "دانلود خودکار درایور", "نصب خودکار درایور"], "SystemPropertiesHardware.exe", "", "System Properties › Hardware (asks for admin rights)"),
    r!("run:sys-advanced", "Advanced system settings", "تنظیمات پیشرفته سیستم", ["system properties advanced", "user profiles", "advanced tab", "ویژگی‌های سیستم پیشرفته"], "SystemPropertiesAdvanced.exe", "", "System Properties › Advanced (asks for admin rights)"),
    r!("run:sys-startup", "Startup and Recovery", "راه‌اندازی و بازیابی", ["boot menu timeout", "default operating system", "dual boot", "dump file", "memory dump", "automatically restart", "blue screen", "bsod", "صفحه آبی", "دامپ", "منوی بوت", "سیستم عامل پیش فرض"], "SystemPropertiesAdvanced.exe", "", "System Properties › Advanced; click Settings under Startup and Recovery (no direct command; asks for admin rights)"),
    r!("run:sys-protection", "System protection", "حفاظت سیستم", ["create restore point", "restore point", "system protection", "make restore point", "shadow copy", "ساخت نقطه بازیابی", "نقطه بازیابی", "حفاظت از سیستم"], "SystemPropertiesProtection.exe", "", "System Properties › System Protection (asks for admin rights)"),
    r!("run:sys-remote", "Remote settings", "تنظیمات ریموت", ["remote assistance", "allow remote connections", "remote desktop settings", "اجازه ریموت", "کمک از راه دور"], "SystemPropertiesRemote.exe", "", "System Properties › Remote (asks for admin rights)"),
    r!("run:sys-perf", "Performance options", "گزینه‌های کارایی", ["visual effects", "adjust for best performance", "best performance", "best appearance", "animations", "processor scheduling", "show thumbnails", "font smoothing", "جلوه‌های تصویری", "بهترین کارایی", "کارایی ویندوز", "افکت‌ها"], "SystemPropertiesPerformance.exe", "", "Performance Options › Visual Effects (asks for admin rights)"),
    r!("run:sys-virtualmem", "Virtual memory", "حافظه مجازی", ["page file", "pagefile", "paging file", "swap", "pagefile.sys", "virtual ram", "فایل پیجینگ", "پیج فایل", "رم مجازی"], "SystemPropertiesPerformance.exe", "", "Performance Options; Advanced tab › Virtual memory › Change (no direct command; asks for admin rights)"),
    r!("run:sys-dep", "Data Execution Prevention", "جلوگیری از اجرای داده", ["dep", "nx", "data execution", "دی ای پی"], "SystemPropertiesDataExecutionPrevention.exe", "", "Performance Options › Data Execution Prevention (asks for admin rights)"),
    // Control Panel and its classic dialogs
    r!("run:control.exe", "Control Panel", "کنترل پنل", ["control panel", "classic settings", "کنترل‌پنل"], "control.exe", "", "Control Panel"),
    r!("run:admintools", "Windows Tools", "ابزارهای ویندوز", ["administrative tools", "admin tools", "windows tools", "ابزارهای مدیریتی"], "control.exe", "/name Microsoft.AdministrativeTools", "Windows Tools folder"),
    r!("run:mmsys.cpl", "Playback devices", "دستگاه‌های پخش", ["sound control panel", "playback", "default audio device", "speaker properties classic", "audio enhancements", "sample rate", "bit depth", "mmsys", "mmsys.cpl", "تنظیمات کلاسیک صدا", "دستگاه پخش پیش فرض"], "rundll32.exe", "shell32.dll,Control_RunDLL mmsys.cpl,,0", "Sound › Playback"),
    r!("run:sound-rec", "Recording devices", "دستگاه‌های ضبط", ["recording", "recording tab", "microphone level", "mic boost", "stereo mix", "listen to this device", "ضبط صدا", "دستگاه ضبط", "میکروفون کلاسیک"], "rundll32.exe", "shell32.dll,Control_RunDLL mmsys.cpl,,1", "Sound › Recording"),
    r!("run:sound-scheme", "Sound scheme", "طرح صدا", ["system sounds", "windows sounds", "startup sound", "notification sound", "sound effects", "change system sounds", "صداهای سیستم", "صدای ویندوز", "صدای اعلان"], "rundll32.exe", "shell32.dll,Control_RunDLL mmsys.cpl,,2", "Sound › Sounds"),
    r!("run:sound-comm", "Communications sound", "صدا هنگام تماس", ["communications", "reduce other sounds", "ducking", "volume drops during call", "کاهش صدا هنگام تماس"], "rundll32.exe", "shell32.dll,Control_RunDLL mmsys.cpl,,3", "Sound › Communications"),
    r!("run:main.cpl", "Mouse properties", "ویژگی‌های ماوس", ["double click speed", "mouse buttons", "switch primary button", "click lock", "main.cpl", "سرعت دابل کلیک", "دکمه‌های ماوس"], "rundll32.exe", "shell32.dll,Control_RunDLL main.cpl,,0", "Mouse Properties › Buttons"),
    r!("run:mouse-pointers", "Mouse pointers", "نشانگرهای ماوس", ["cursor scheme", "pointer scheme", "custom cursor", "change cursor", "cursor shadow", "شکل نشانگر", "طرح نشانگر", "تغییر نشانگر"], "rundll32.exe", "shell32.dll,Control_RunDLL main.cpl,,1", "Mouse Properties › Pointers"),
    r!("run:mouse-options", "Pointer options", "گزینه‌های نشانگر", ["enhance pointer precision", "mouse acceleration", "pointer trails", "snap to default button", "شتاب ماوس", "دقت نشانگر"], "rundll32.exe", "shell32.dll,Control_RunDLL main.cpl,,2", "Mouse Properties › Pointer Options"),
    r!("run:mouse-wheel", "Mouse wheel", "چرخ ماوس", ["scroll lines", "lines to scroll", "horizontal scrolling", "خطوط اسکرول", "سرعت اسکرول"], "rundll32.exe", "shell32.dll,Control_RunDLL main.cpl,,3", "Mouse Properties › Wheel"),
    r!("run:keyboard", "Keyboard properties", "ویژگی‌های صفحه‌کلید", ["repeat rate", "repeat delay", "key repeat", "cursor blink rate", "سرعت تکرار کلید", "تاخیر تکرار", "چشمک زدن مکان نما"], "rundll32.exe", "shell32.dll,Control_RunDLL main.cpl,@1", "Keyboard Properties › Speed"),
    r!("run:input-hotkeys", "Input language hot keys", "کلید میانبر تغییر زبان", ["alt shift", "ctrl shift", "language switch shortcut", "change keyboard shortcut", "switch input language", "text services", "تغییر زبان با کلید", "شیفت آلت", "میانبر تغییر زبان کیبورد"], "rundll32.exe", "shell32.dll,Control_RunDLL input.dll,,{C07337D3-DB2C-4D0B-9A93-B722A6C106E2}{HOTKEYS}", "Text Services and Input Languages › Advanced Key Settings (Change Key Sequence)"),
    r!("run:time", "Date and time (classic)", "تاریخ و ساعت (کلاسیک)", ["timedate.cpl", "change time zone", "classic date and time", "تغییر ساعت"], "rundll32.exe", "shell32.dll,Control_RunDLL timedate.cpl,,0", "Date and Time dialog"),
    r!("run:time-clocks", "Additional clocks", "ساعت‌های اضافی", ["second clock", "two time zones", "world clock", "ساعت دوم"], "rundll32.exe", "shell32.dll,Control_RunDLL timedate.cpl,,1", "Date and Time › Additional Clocks"),
    r!("run:time-internet", "Internet time server", "سرور زمان اینترنت", ["time server", "ntp", "time.windows.com", "sync clock", "internet time", "سرور زمان", "همگام سازی ساعت"], "rundll32.exe", "shell32.dll,Control_RunDLL timedate.cpl", "Date and Time; Internet Time is the third tab (its tab argument is ignored)"),
    r!("run:region", "Region (classic formats)", "منطقه (قالب‌های کلاسیک)", ["intl.cpl", "decimal symbol", "digit grouping", "currency format", "short date", "list separator", "additional settings", "جداکننده اعشار", "علامت اعشار", "واحد پول"], "rundll32.exe", "shell32.dll,Control_RunDLL intl.cpl,,0", "Region › Formats"),
    r!("run:region-admin", "Language for non-Unicode programs", "زبان برنامه‌های غیر یونیکد", ["non-unicode", "system locale", "unicode", "utf-8", "beta utf-8", "garbled text", "copy settings to welcome screen", "یونیکد", "غیر یونیکد", "فارسی بهم ریخته", "حروف ناخوانا"], "rundll32.exe", "shell32.dll,Control_RunDLL intl.cpl,,1", "Region › Administrative"),
    r!("run:inet", "Internet Options", "گزینه‌های اینترنت", ["inetcpl", "internet properties", "home page", "browsing history", "گزینه‌های اینترنت"], "rundll32.exe", "shell32.dll,Control_RunDLL inetcpl.cpl,,0", "Internet Properties › General"),
    r!("run:inet-security", "Internet security zones", "منطقه‌های امنیتی اینترنت", ["security zones", "trusted sites", "intranet", "سایت‌های مورد اعتماد"], "rundll32.exe", "shell32.dll,Control_RunDLL inetcpl.cpl,,1", "Internet Properties › Security"),
    r!("run:inet-privacy", "Internet privacy and pop-ups", "حریم خصوصی اینترنت", ["cookies", "pop-up blocker", "popup", "کوکی", "پاپ آپ"], "rundll32.exe", "shell32.dll,Control_RunDLL inetcpl.cpl,,2", "Internet Properties › Privacy"),
    r!("run:inet-content", "Internet certificates and AutoComplete", "گواهی‌ها و تکمیل خودکار اینترنت", ["certificates", "autocomplete", "ssl state", "clear ssl state", "پاک کردن ssl"], "rundll32.exe", "shell32.dll,Control_RunDLL inetcpl.cpl,,3", "Internet Properties › Content"),
    r!("run:inet-connections", "LAN and proxy settings", "تنظیمات LAN و پراکسی", ["lan settings", "proxy", "proxy server", "automatically detect settings", "automatic configuration script", "pac", "internet connections", "تنظیمات lan", "پراکسی", "پروکسی", "تنظیمات پراکسی"], "rundll32.exe", "shell32.dll,Control_RunDLL inetcpl.cpl,,4", "Internet Properties › Connections (LAN settings button)"),
    r!("run:inet-advanced", "Internet advanced options", "گزینه‌های پیشرفته اینترنت", ["tls", "ssl", "tls 1.2", "tls 1.3", "reset internet settings", "تی ال اس"], "rundll32.exe", "shell32.dll,Control_RunDLL inetcpl.cpl,,6", "Internet Properties › Advanced"),
    r!("run:joy", "Game controllers", "کنترلرهای بازی", ["joystick", "gamepad", "controller", "joy.cpl", "calibrate controller", "دسته بازی", "جوی استیک"], "rundll32.exe", "shell32.dll,Control_RunDLL joy.cpl", "Game Controllers"),
    r!("run:phone-modem", "Phone and Modem", "تلفن و مودم", ["dialing rules", "telephon", "modems", "قوانین شماره گیری"], "rundll32.exe", "shell32.dll,Control_RunDLL telephon.cpl", "Phone and Modem"),
    r!("run:indexing", "Indexing Options", "گزینه‌های فهرست‌بندی", ["indexing options", "rebuild index", "indexed locations", "search index", "بازسازی ایندکس", "ایندکس"], "rundll32.exe", "shell32.dll,Control_RunDLL srchadmin.dll", "Indexing Options"),
    r!("run:folders", "Folder options", "گزینه‌های پوشه", ["file explorer options", "گزینه‌های فایل اکسپلورر", "open file explorer to", "single click", "privacy recent files", "clear file explorer history", "تک کلیک"], "rundll32.exe", "shell32.dll,Options_RunDLL 0", "Folder Options › General"),
    r!("run:folders-view", "Folder view options", "گزینه‌های نمایش پوشه", ["hidden files", "show hidden files", "file extensions", "hide extensions", "protected operating system files", "show full path", "نمایش فایل‌های مخفی", "پسوند فایل‌ها", "نمایش پسوند"], "rundll32.exe", "shell32.dll,Options_RunDLL 7", "Folder Options › View"),
    r!("run:folders-search", "Folder search options", "گزینه‌های جستجوی پوشه", ["search file contents", "include system directories", "جستجوی محتوای فایل"], "rundll32.exe", "shell32.dll,Options_RunDLL 2", "Folder Options › Search"),
    r!("run:fonts-folder", "Fonts folder", "پوشه فونت‌ها", ["windows fonts", "font folder", "پوشه فونت"], "control.exe", "/name Microsoft.Fonts", "Fonts folder (Control Panel)"),
    r!("run:credentials", "Credential Manager", "مدیریت اعتبارنامه‌ها", ["saved passwords", "credentials", "web credentials", "رمزهای ذخیره‌شده"], "control.exe", "/name Microsoft.CredentialManager", "Credential Manager › Web Credentials"),
    r!("run:cred-windows", "Windows credentials", "اعتبارنامه‌های ویندوز", ["windows credentials", "network passwords", "saved network password", "stored credentials", "رمز شبکه ذخیره شده"], "control.exe", "/name Microsoft.CredentialManager /page ?SelectedVault=CredmanVault", "Credential Manager › Windows Credentials"),
    r!("run:keymgr", "Stored user names and passwords", "نام‌های کاربری و رمزهای ذخیره‌شده", ["keymgr", "stored passwords", "backup credentials", "رمزهای ذخیره شده ویندوز"], "rundll32.exe", "keymgr.dll,KRShowKeyMgr", "Stored User Names and Passwords dialog"),
    r!("run:color", "Color management", "مدیریت رنگ", ["color profile", "icc", "icm", "colorcpl", "پروفایل رنگ"], "colorcpl.exe", "", "Color Management › Devices"),
    r!("run:dccw", "Calibrate display color", "کالیبره کردن رنگ نمایشگر", ["calibrate", "display calibration", "gamma", "dccw", "کالیبره", "گاما", "کالیبراسیون"], "dccw.exe", "", "Display Color Calibration (asks for admin rights)"),
    r!("run:cleartype", "ClearType text tuner", "تنظیم متن ClearType", ["cleartype", "blurry text", "font smoothing", "sharp text", "cttune", "متن تار", "کلیر تایپ"], "cttune.exe", "", "ClearType Text Tuner"),
    r!("run:print-server", "Print server properties", "ویژگی‌های سرور چاپ", ["printer drivers", "remove printer driver", "print server", "forms", "printer ports", "درایور پرینتر", "حذف درایور چاپگر"], "rundll32.exe", "printui.dll,PrintUIEntry /s", "Print Server Properties › Forms"),
    r!("run:devices-printers", "Devices and Printers", "دستگاه‌ها و چاپگرها", ["devices and printers", "classic printers"], "control.exe", "/name Microsoft.DevicesAndPrinters", "Devices and Printers (Control Panel)"),
    r!("run:ncpa.cpl", "Network connections", "اتصالات شبکه", ["adapters", "network adapters", "adapter settings", "change adapter options", "ncpa", "ncpa.cpl", "کارت شبکه", "کارت‌های شبکه", "تنظیمات آداپتور"], "control.exe", "ncpa.cpl", "Network Connections folder"),
    r!("run:net-center", "Network and Sharing Center", "مرکز شبکه و اشتراک‌گذاری", ["network and sharing center", "sharing center", "set up a new connection", "مرکز شبکه"], "control.exe", "/name Microsoft.NetworkAndSharingCenter", "Network and Sharing Center"),
    r!("run:firewall", "Firewall", "فایروال", ["windows defender firewall", "firewall.cpl", "فایروال ویندوز", "restore firewall defaults", "فایروال", "دیوار آتش"], "control.exe", "/name Microsoft.WindowsFirewall", "Windows Defender Firewall (Control Panel)"),
    r!("run:firewall-apps", "Allow an app through firewall", "اجازه دادن به برنامه در فایروال", ["allow app", "allowed apps", "firewall exception", "unblock app", "اجازه فایروال", "استثنای فایروال"], "control.exe", "/name Microsoft.WindowsFirewall /page pageConfigureApps", "Firewall › Allowed apps"),
    r!("run:wf.msc", "Advanced firewall rules", "قوانین پیشرفته فایروال", ["firewall with advanced security", "فایروال پیشرفته", "inbound rules", "outbound rules", "open port", "port", "firewall rule", "wf.msc", "باز کردن پورت", "قانون فایروال", "پورت"], "mmc.exe", "wf.msc", "Windows Defender Firewall with Advanced Security (asks for admin rights)"),
    r!("run:powercfg.cpl", "Power options", "گزینه‌های انرژی", ["power plan", "power scheme", "high performance", "ultimate performance", "balanced", "powercfg", "طرح انرژی", "پاور پلن", "کارایی بالا"], "control.exe", "powercfg.cpl", "Power Options › power plans"),
    r!("run:power-buttons", "Power button and lid", "دکمه پاور و درب لپ‌تاپ", ["power button", "fast startup", "hibernate", "show hibernate", "lid close", "closing the lid", "sleep button", "what the power buttons do", "راه‌اندازی سریع", "هایبرنیت", "دکمه پاور", "بستن درب لپتاپ", "فست استارتاپ"], "control.exe", "/name Microsoft.PowerOptions /page pageGlobalSettings", "Power Options › Choose what the power buttons do"),
    r!("run:power-plan", "Edit power plan", "ویرایش طرح انرژی", ["plan settings", "turn off display after", "put computer to sleep", "change plan settings", "زمان خاموشی صفحه"], "control.exe", "/name Microsoft.PowerOptions /page pagePlanSettings", "Power Options › Edit Plan Settings (current plan)"),
    r!("run:power-advanced", "Advanced power settings", "تنظیمات پیشرفته انرژی", ["processor power management", "minimum processor state", "maximum processor state", "usb selective suspend", "pci express link state", "wake timers", "حداکثر وضعیت پردازنده", "مدیریت انرژی پردازنده"], "control.exe", "powercfg.cpl,,3", "Power Options › Advanced settings dialog"),
    r!("run:appwiz.cpl", "Programs and Features", "برنامه‌ها و ویژگی‌ها", ["add remove programs", "uninstall a program", "appwiz", "appwiz.cpl", "repair program", "افزودن یا حذف برنامه"], "control.exe", "appwiz.cpl", "Programs and Features"),
    r!("run:winfeatures", "Windows features", "ویژگی‌های ویندوز", ["turn windows features on or off", "hyper-v", "wsl", "windows subsystem for linux", "net framework 3.5", "telnet", "windows sandbox", "iis", "smb1", "optionalfeatures", "هایپر وی", "ویژگی‌های ویندوز"], "optionalfeatures.exe", "", "Turn Windows features on or off (asks for admin rights)"),
    r!("run:useraccounts", "User Accounts", "حساب‌های کاربری", ["change account type", "manage another account", "make administrator", "account type", "تغییر نوع حساب", "حساب کاربری"], "control.exe", "/name Microsoft.UserAccounts", "User Accounts (Control Panel)"),
    r!("run:netplwiz", "User accounts (advanced)", "حساب‌های کاربری (پیشرفته)", ["netplwiz", "userpasswords2", "control userpasswords2", "auto login", "automatic login", "sign in without password", "ورود خودکار", "ورود بدون رمز"], "netplwiz.exe", "", "User Accounts dialog (asks for admin rights)"),
    r!("run:uac", "User Account Control settings", "تنظیمات کنترل حساب کاربری", ["uac", "user account control", "disable uac", "یو ای سی", "کنترل حساب کاربری"], "UserAccountControlSettings.exe", "", "User Account Control Settings"),
    r!("run:security-maintenance", "Security and Maintenance", "امنیت و نگهداری", ["action center", "maintenance", "automatic maintenance", "start maintenance", "نگهداری"], "control.exe", "/name Microsoft.ActionCenter", "Security and Maintenance"),
    r!("run:reliability", "Reliability Monitor", "پایش اعتمادپذیری", ["reliability history", "crash history", "app crashes", "problem history", "تاریخچه کرش"], "control.exe", "/name Microsoft.ActionCenter /page pageReliabilityView", "Reliability Monitor"),
    r!("run:backup7", "Backup and Restore (Windows 7)", "پشتیبان‌گیری و بازیابی (ویندوز ۷)", ["system image", "create system image", "windows 7 backup", "ایمیج سیستم"], "control.exe", "/name Microsoft.BackupAndRestore", "Backup and Restore (Windows 7)"),
    r!("run:filehistory", "File History", "تاریخچه فایل", ["file history", "restore files", "backup files"], "control.exe", "/name Microsoft.FileHistory", "File History"),
    r!("run:bitlocker", "BitLocker Drive Encryption", "رمزگذاری درایو BitLocker", ["bitlocker", "encrypt drive", "recovery key", "bitlocker recovery key", "suspend bitlocker", "بیت لاکر", "کلید بازیابی"], "control.exe", "/name Microsoft.BitLockerDriveEncryption", "BitLocker Drive Encryption"),
    r!("run:storagespaces", "Storage Spaces", "فضاهای ذخیره‌سازی", ["storage spaces", "storage pool", "raid", "mirror drives", "رید"], "control.exe", "/name Microsoft.StorageSpaces", "Storage Spaces"),
    r!("run:synccenter", "Sync Center", "مرکز همگام‌سازی", ["sync center", "offline files", "فایل‌های آفلاین"], "control.exe", "/name Microsoft.SyncCenter", "Sync Center"),
    r!("run:tts", "Text to Speech", "متن به گفتار", ["tts", "voice speed", "speech properties", "sapi", "default voice"], "control.exe", "/name Microsoft.TextToSpeech", "Speech Properties › Text to Speech"),
    r!("run:mobility", "Windows Mobility Center", "مرکز تحرک ویندوز", ["mobility center", "mblctr"], "control.exe", "/name Microsoft.MobilityCenter", "Windows Mobility Center (laptops)"),
    r!("run:recovery-cpl", "Recovery (Control Panel)", "بازیابی (کنترل پنل)", ["advanced recovery tools", "open system restore", "configure system restore"], "control.exe", "/name Microsoft.Recovery", "Recovery › Advanced recovery tools"),
    r!("run:rstrui", "System Restore", "بازگردانی سیستم", ["system restore", "restore system", "roll back", "rstrui", "سیستم ریستور", "بازگرداندن سیستم", "ریستور ویندوز"], "rstrui.exe", "", "System Restore wizard (asks for admin rights)"),
    r!("run:recoverydrive", "Create a recovery drive", "ساخت درایو بازیابی", ["recovery drive", "recovery usb", "فلش بازیابی"], "RecoveryDrive.exe", "", "Recovery Drive wizard (asks for admin rights)"),
    // Consoles and tools
    r!("run:devmgmt.msc", "Device Manager", "مدیریت دستگاه", ["drivers", "hardware", "device manager", "update driver", "devmgmt", "درایورها", "سخت افزار", "دیوایس منیجر", "آپدیت درایور"], "mmc.exe", "devmgmt.msc", "Device Manager"),
    r!("run:diskmgmt.msc", "Disk Management", "مدیریت دیسک", ["partition", "format drive", "extend volume", "shrink volume", "change drive letter", "diskmgmt", "پارتیشن بندی", "فرمت", "تغییر حرف درایو"], "mmc.exe", "diskmgmt.msc", "Disk Management (asks for admin rights)"),
    r!("run:services.msc", "Services", "سرویس‌ها", ["service", "windows services", "services.msc", "سرویس"], "mmc.exe", "services.msc", "Services"),
    r!("run:taskschd.msc", "Task Scheduler", "زمان‌بندی وظایف", ["scheduled tasks", "cron", "taskschd", "زمانبندی"], "mmc.exe", "taskschd.msc", "Task Scheduler"),
    r!("run:eventvwr.msc", "Event Viewer", "نمایشگر رویداد", ["logs", "event log", "windows logs", "eventvwr", "لاگ", "رویدادها"], "mmc.exe", "eventvwr.msc", "Event Viewer"),
    r!("run:compmgmt.msc", "Computer Management", "مدیریت رایانه", ["management", "compmgmt", "مدیریت کامپیوتر"], "mmc.exe", "compmgmt.msc", "Computer Management (asks for admin rights)"),
    r!("run:gpedit.msc", "Local Group Policy Editor", "ویرایشگر خط‌مشی گروه", ["group policy", "gpedit", "policy", "policies", "گروپ پالیسی", "سیاست گروه"], "mmc.exe", "gpedit.msc", "Local Group Policy Editor (asks for admin rights; not on Windows Home)"),
    r!("run:secpol.msc", "Local Security Policy", "خط‌مشی امنیتی محلی", ["secpol", "security policy", "password policy", "user rights assignment", "سیاست امنیتی"], "mmc.exe", "secpol.msc", "Local Security Policy (asks for admin rights; not on Windows Home)"),
    r!("run:lusrmgr.msc", "Local Users and Groups", "کاربران و گروه‌های محلی", ["local users", "groups", "lusrmgr", "administrators group", "کاربران محلی", "گروه‌ها"], "mmc.exe", "lusrmgr.msc", "Local Users and Groups (asks for admin rights; not on Windows Home)"),
    r!("run:certmgr.msc", "Certificates (current user)", "گواهی‌ها (کاربر فعلی)", ["certificates", "certificate", "certmgr", "root ca", "trusted root", "personal certificates", "گواهی", "سرتیفیکیت", "گواهینامه"], "mmc.exe", "certmgr.msc", "Certificates - Current User"),
    r!("run:certlm.msc", "Certificates (local computer)", "گواهی‌ها (رایانه)", ["machine certificates", "certlm", "computer certificates"], "mmc.exe", "certlm.msc", "Certificates - Local Computer (asks for admin rights)"),
    r!("run:fsmgmt.msc", "Shared Folders", "پوشه‌های اشتراکی", ["shares", "shared folders", "open files", "sessions", "fsmgmt", "اشتراک ها"], "mmc.exe", "fsmgmt.msc", "Shared Folders (asks for admin rights)"),
    r!("run:perfmon.msc", "Performance Monitor", "نمایشگر کارایی", ["perfmon", "performance counters", "data collector sets", "مانیتور کارایی"], "mmc.exe", "perfmon.msc", "Performance Monitor (asks for admin rights)"),
    r!("run:tpm.msc", "TPM Management", "مدیریت TPM", ["tpm", "trusted platform module", "clear tpm", "تی پی ام"], "mmc.exe", "tpm.msc", "TPM Management (asks for admin rights)"),
    r!("run:comexp.msc", "Component Services", "سرویس‌های کامپوننت", ["dcom", "com+", "dcomcnfg", "comexp"], "mmc.exe", "comexp.msc", "Component Services"),
    r!("run:printmanagement.msc", "Print Management", "مدیریت چاپ", ["print queues", "printer queue", "print management"], "mmc.exe", "printmanagement.msc", "Print Management (asks for admin rights)"),
    r!("run:wmimgmt.msc", "WMI Control", "کنترل WMI", ["wmi", "wmimgmt"], "mmc.exe", "WmiMgmt.msc", "WMI Control (asks for admin rights)"),
    r!("run:virtmgmt.msc", "Hyper-V Manager", "مدیریت Hyper-V", ["hyper-v manager", "virtual machines", "vm", "ماشین مجازی"], "mmc.exe", "virtmgmt.msc", "Hyper-V Manager (asks for admin rights)"),
    r!("run:regedit.exe", "Registry Editor", "ویرایشگر رجیستری", ["registry", "regedit", "رجیستری"], "regedit.exe", "", "Registry Editor (asks for admin rights)"),
    r!("run:msconfig", "System Configuration", "پیکربندی سیستم", ["msconfig", "boot options", "safe mode", "selective startup", "boot", "سیف مود", "حالت امن", "بوت"], "msconfig.exe", "", "System Configuration › General (asks for admin rights)"),
    r!("run:msinfo32", "System Information", "اطلاعات سیستم", ["system info", "msinfo", "msinfo32", "bios version", "bios mode", "motherboard", "secure boot state", "اطلاعات سیستم", "نسخه بایوس", "مادربرد"], "msinfo32.exe", "", "System Information › System Summary"),
    r!("run:resmon", "Resource Monitor", "نمایشگر منابع", ["resmon", "resource monitor", "which process uses file", "network usage per app", "disk activity", "مانیتور منابع"], "resmon.exe", "", "Resource Monitor (asks for admin rights)"),
    r!("run:dxdiag", "DirectX Diagnostic Tool", "ابزار عیب‌یابی DirectX", ["dxdiag", "directx", "directx version", "graphics driver version", "دایرکت ایکس"], "dxdiag.exe", "", "DirectX Diagnostic Tool › System"),
    r!("run:winver", "Windows version", "نسخه ویندوز", ["winver", "about windows", "build number", "os build", "windows build", "شماره بیلد", "ورژن ویندوز"], "winver.exe", "", "About Windows (version and build)"),
    r!("run:cleanmgr", "Disk Cleanup", "پاکسازی دیسک", ["cleanmgr", "clean system files", "delete temp files", "windows update cleanup", "پاکسازی دیسک", "پاک کردن فایل‌های موقت", "دیسک کلین آپ"], "cleanmgr.exe", "", "Disk Cleanup (drive choice first)"),
    r!("run:dfrgui", "Defragment and optimize drives", "یکپارچه‌سازی و بهینه‌سازی درایوها", ["defrag", "defragment", "optimize drives", "trim", "dfrgui", "دیفرگ", "یکپارچه سازی"], "dfrgui.exe", "", "Optimize Drives (asks for admin rights)"),
    r!("run:mdsched", "Windows Memory Diagnostic", "عیب‌یابی حافظه ویندوز", ["memory test", "ram test", "mdsched", "memory diagnostic", "تست رم", "تست حافظه"], "MdSched.exe", "", "Windows Memory Diagnostic (asks for admin rights)"),
    r!("run:charmap", "Character Map", "نقشه نویسه‌ها", ["charmap", "special characters", "symbols", "unicode character", "کاراکتر خاص", "نماد"], "charmap.exe", "", "Character Map"),
    r!("run:osk", "On-Screen Keyboard", "صفحه‌کلید روی صفحه", ["osk", "virtual keyboard", "کیبورد مجازی", "کیبورد روی صفحه"], "osk.exe", "", "On-Screen Keyboard"),
    r!("run:mstsc", "Remote Desktop Connection", "اتصال به دسک‌تاپ از راه دور", ["mstsc", "rdp client", "connect to remote pc", "remote desktop client", "ریموت دسکتاپ", "اتصال ریموت"], "mstsc.exe", "", "Remote Desktop Connection"),
    r!("run:odbc", "ODBC data sources", "منابع داده ODBC", ["odbc", "dsn", "odbcad32"], "odbcad32.exe", "", "ODBC Data Source Administrator (asks for admin rights)"),
    r!("run:bt-files", "Bluetooth file transfer", "انتقال فایل بلوتوث", ["send file bluetooth", "receive file bluetooth", "fsquirt", "ارسال فایل با بلوتوث", "دریافت فایل بلوتوث"], "fsquirt.exe", "", "Bluetooth File Transfer"),
    // Folders and files
    r!("run:hosts", "Hosts file", "فایل hosts", ["hosts", "host file", "etc hosts", "drivers etc", "block site", "فایل هاست", "هاست"], "notepad.exe", r"%SystemRoot%\System32\drivers\etc\hosts", "Notepad, hosts file (saving needs admin: use the admin row)"),
    ra!("run:hosts-admin", "Hosts file as admin", "فایل hosts با دسترسی مدیر", ["edit hosts", "admin", "as administrator", "ویرایش هاست", "ادمین"], "notepad.exe", r"%SystemRoot%\System32\drivers\etc\hosts", "Notepad as administrator, hosts file (asks for admin rights)"),
    r!("run:startup-folder", "Startup folder", "پوشه استارتاپ", ["shell:startup", "startup folder", "autostart folder", "پوشه startup"], "shell:startup", "", "Startup folder (File Explorer)"),
    r!("run:temp-folder", "Temporary files folder", "پوشه فایل‌های موقت", ["temp", "%temp%", "temp folder", "temporary files", "تمپ", "پوشه تمپ"], "%TEMP%", "", "Your Temp folder (File Explorer)"),
];

/// On/off settings changed right in the result (none of them is in Quick Settings).
pub const TOGGLES: &[Setting] = &[
    t!("transparency", "Transparency effects", "جلوه‌های شفافیت", ["transparency", "transparent", "blur", "acrylic", "شفافیت", "شفاف"], "ms-settings:colors"),
    t!("titleaccent", "Accent colour on title bars", "رنگ تاکیدی روی نوار عنوان", ["title bar color", "title bars", "window borders", "accent", "نوار عنوان", "رنگ پنجره"], "ms-settings:colors"),
    t!("fileext", "Show file extensions", "نمایش پسوند فایل‌ها", ["extensions", "file extension", "hide extensions", "پسوند", "پسوند فایل"], "run:folders-view"),
    t!("hiddenfiles", "Show hidden files", "نمایش فایل‌های مخفی", ["hidden", "hidden files", "hidden folders", "مخفی", "فایل مخفی", "پوشه مخفی"], "run:folders-view"),
    t!("cliphistory", "Clipboard history", "تاریخچه کلیپ‌بورد", ["clipboard history", "win v", "تاریخچه کپی"], "ms-settings:clipboard"),
];

/// The plain «DNS» row (its Settings page): the Ethernet page when a cable is in use, else the Wi-Fi page.
pub const NET: &[Setting] = &[Setting {
    id: "net:dns",
    en: "Ethernet or Wi-Fi settings (DNS, IP)",
    fa: "تنظیمات اترنت یا وای‌فای (DNS و IP)",
    words: &["dns settings", "change dns", "dns server", "ip settings", "static ip", "تغییر dns", "تنظیمات دی ان اس", "تغییر دی ان اس", "آی پی ثابت"],
    uri: "net:dns",
    kind: Kind::Link,
    admin: false,
}];

pub fn tool(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.s.id == id)
}

pub fn find(id: &str) -> Option<&'static Setting> {
    if id.starts_with(crate::netadapt::PREFIX) {
        return Some(crate::netadapt::setting(&id[crate::netadapt::PREFIX.len()..]));
    }
    PAGES.iter().chain(TOGGLES).chain(NET).find(|s| s.id == id).or_else(|| tool(id).map(|t| &t.s))
}

/// Every static row (pages, tools, switches, the DNS row; adapters are added at search time).
pub fn all() -> impl Iterator<Item = &'static Setting> {
    PAGES.iter().chain(TOOLS.iter().map(|t| &t.s)).chain(TOGGLES).chain(NET)
}

/// A tool whose program or console is missing on this PC (gpedit on Windows Home, Hyper-V not installed) is not offered.
fn available(t: &Tool) -> bool {
    static AV: std::sync::OnceLock<Vec<bool>> = std::sync::OnceLock::new();
    let av = AV.get_or_init(|| {
        let sys = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join("System32");
        TOOLS
            .iter()
            .map(|t| {
                let f = if t.file == "mmc.exe" { t.args } else { t.file };
                // only System32 programs and consoles are checked; control.exe pages, folders and Windows programs stay
                if !(f.ends_with(".msc") || f.ends_with(".exe")) || ["control.exe", "notepad.exe", "regedit.exe", "rundll32.exe"].contains(&f) {
                    return true;
                }
                sys.join(f).exists()
            })
            .collect()
    });
    TOOLS.iter().position(|x| std::ptr::eq(x, t)).map(|i| av[i]).unwrap_or(true)
}

// ---------------------------------------------------------------------------------------------------------------
// search

/// Words that only say "settings" ("تنظیمات صفحه قفل" = "lock screen").
const FILLER: &[&str] = &["settings", "setting", "تنظیمات", "تنظیم", "page", "options", "تنظیمات‌", "change", "open"];

fn words(s: &str) -> Vec<String> {
    crate::search::fold(s).split(|c: char| c.is_whitespace() || c == '-' || c == '/' || c == '(' || c == ')' || c == '·' || c == ',').filter(|w| !w.is_empty()).map(String::from).collect()
}

/// One typed word against one word of a name: a start ("pers" -> personalization), the same stem ("personalize" ->
/// personalization, "notify" -> notifications), or the same word.
fn word_hit(q: &str, w: &str) -> bool {
    if w.starts_with(q) {
        return true;
    }
    let (qc, wc): (Vec<char>, Vec<char>) = (q.chars().collect(), w.chars().collect());
    if qc.len() < 5 {
        return false;
    }
    let common = qc.iter().zip(&wc).take_while(|(a, b)| a == b).count();
    common >= 5 && common + 2 >= qc.len().min(wc.len())
}

/// How well `q` finds setting `s`: the best of its names, then every typed word in some word of its names.
/// None for weak matches (letters in order), which bring noise with hundreds of pages.
pub fn score(q: &str, s: &Setting) -> Option<(i32, Vec<usize>, usize)> {
    let qw: Vec<String> = words(q).into_iter().filter(|w| !FILLER.contains(&w.as_str())).collect();
    if qw.is_empty() {
        return None;
    }
    let qn = qw.join(" ");
    // the whole query too, filler words included, when they are part of a name ("folder options", "page file")
    let fw = words(q);
    let full = fw.join(" ");
    let mut names: Vec<&str> = vec![s.en, s.fa];
    names.extend_from_slice(s.words);
    // a hit in the page's own name beats the same hit in one of its other words ("display": Advanced display above
    // Language and region's "display language"); typed words that are whole words of the name beat word starts
    // ("lan" -> LAN settings, not Language)
    let best = names
        .iter()
        .enumerate()
        .flat_map(|(i, n)| {
            let a = crate::search::score(&qn, n).filter(|x| x.0 >= 400).map(|(sc, m)| (sc, m, i, &qw));
            // a name that holds every typed word beats one that holds only the words left after the filler
            let b = (full != qn).then(|| crate::search::score(&full, n)).flatten().filter(|x| x.0 >= 400).map(|(sc, m)| (sc + 60, m, i, &fw));
            a.into_iter().chain(b)
        })
        .map(|(sc, m, i, qw)| {
            // «رنگ‌ها»: a Persian suffix after a half-space keeps «رنگ» a whole word
            let nw = words(&names[i].replace('\u{200C}', " "));
            let whole = qw.iter().all(|w| nw.contains(w));
            (if i > 1 { sc - 150 } else { sc } + if whole { 25 } else { 0 }, m, i)
        })
        .max_by_key(|x| x.0);
    if best.is_some() {
        return best;
    }
    // every typed word in some word of any of its names ("change wallpaper", "personalize")
    let bag: Vec<String> = names.iter().flat_map(|n| words(n)).collect();
    let all = qw.iter().all(|q| bag.iter().any(|w| word_hit(q, w)));
    if all {
        // found in the page's own title (not only in its other words): a little higher ("notify" -> Notifications,
        // not Taskbar's "notification area")
        let title: Vec<String> = words(s.en).into_iter().chain(words(s.fa)).collect();
        let in_title = qw.iter().all(|q| title.iter().any(|w| word_hit(q, w)));
        let i = if crate::layout::is_persian(q) { 1 } else { 0 };
        return Some((600 - (qw.len() as i32 - 1) * 10 + if in_title { 20 } else { 0 }, vec![], i));
    }
    None
}

/// The settings pages, classic tools, adapters and in-place switches for `q`.
pub fn search(q: &str, max: usize) -> Vec<crate::search::Hit> {
    let persian = crate::layout::is_persian(q);
    let adapters = crate::netadapt::settings();
    let tools = TOOLS.iter().filter(|t| available(t)).map(|t| &t.s);
    let mut v: Vec<crate::search::Hit> = PAGES
        .iter()
        .chain(tools)
        .chain(TOGGLES)
        .chain(NET)
        .chain(adapters.iter().copied())
        .filter_map(|s| {
            let (sc, m, i) = score(q, s)?;
            let (title, matched) = if i == 1 || (persian && i > 1) { (s.fa.to_string(), if i == 1 { m } else { vec![] }) } else { (s.en.to_string(), if i == 0 { m } else { vec![] }) };
            // a switch a little above the page it lives on; an adapter's own IP/DNS dialog above the general
            // network pages that also know "dns" (Wi-Fi and Ethernet first: the adapter list is in that order)
            let bonus = match s.kind {
                Kind::Toggle => 5,
                _ => match adapters.iter().position(|a| std::ptr::eq(*a, s)) {
                    Some(k) => 80 - 5 * k.min(10) as i32,
                    None => 0,
                },
            };
            Some(crate::search::Hit { kind: "setting", title, detail: detail(s.id).unwrap_or_default(), target: s.id.to_string(), score: sc - 10 + bonus, matched })
        })
        .collect();
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
    v.truncate(max);
    v
}

/// The part of Settings a page is in.
pub fn section(id: &str) -> &'static str {
    let p = id.trim_start_matches("ms-settings:");
    if id.starts_with("run:") {
        return "Windows tool";
    }
    if id.starts_with("windowsdefender:") {
        return "Windows Security";
    }
    if id.starts_with("net:") {
        return "Network and internet";
    }
    if TOGGLES.iter().any(|t| t.id == id) {
        return "Switch";
    }
    match p {
        _ if p.starts_with("display") || p.starts_with("sound") || p.starts_with("storage") || p.starts_with("batterysaver") || ["system", "screenrotation", "nightlight", "notifications", "quiethours", "focus", "powersleep", "energyrecommendations", "disksandvolumes", "savelocations", "crossdevice", "multitasking", "activation", "troubleshoot", "recovery", "project", "remotedesktop", "clipboard", "about", "apps-volume", "systemcomponents", "presence", "recall", "aicomponents"].contains(&p) => "System",
        _ if p.starts_with("network") || p == "datausage" => "Network and internet",
        _ if p.starts_with("personalization") || ["colors", "themes", "lockscreen", "taskbar", "fonts", "deviceusage"].contains(&p) => "Personalization",
        _ if ["bluetooth", "connecteddevices", "printers", "mobile-devices", "camera", "mousetouchpad", "devices-touchpad", "devices-touch", "pen", "wheel", "autoplay", "usb"].contains(&p) => "Bluetooth and devices",
        _ if ["appsfeatures", "advanced-apps", "defaultapps", "optionalfeatures", "appsforwebsites", "videoplayback", "startupapps", "maps"].contains(&p) => "Apps",
        _ if p.starts_with("signinoptions") || ["accounts", "yourinfo", "emailandaccounts", "savedpasskeys", "family-group", "otherusers", "assignedaccess", "backup", "workplace"].contains(&p) => "Accounts",
        _ if p.starts_with("region") || ["dateandtime", "keyboard-advanced", "typing", "speech"].contains(&p) => "Time and language",
        _ if p.starts_with("gaming") => "Gaming",
        _ if p.starts_with("easeofaccess") => "Accessibility",
        _ if p.starts_with("privacy") || ["windowsdefender", "findmydevice", "deviceencryption", "developers", "search", "search-permissions", "cortana-windowssearch"].contains(&p) => "Privacy and security",
        _ if p.starts_with("windowsupdate") || p == "windowsinsider" || p == "delivery-optimization" => "Windows Update",
        _ => "Settings",
    }
}

/// A Segoe Fluent Icons glyph for a page, tool or switch.
pub fn glyph(id: &str) -> Option<u32> {
    if id.starts_with("net:") {
        return Some(0xE968);
    }
    if id.starts_with("windowsdefender:") {
        return Some(0xEA18);
    }
    if let Some(r) = id.strip_prefix("run:") {
        let g = match r {
            "envvars" | "envvars-admin" | "regedit.exe" | "hosts" | "hosts-admin" => 0xE943,
            _ if r.starts_with("sys") || r == "msinfo32" || r == "winver" || r == "dxdiag" || r == "msconfig" => 0xE7F8,
            _ if r.starts_with("sound") || r == "mmsys.cpl" || r == "tts" => 0xE767,
            _ if r.starts_with("mouse") || r == "main.cpl" => 0xE962,
            "keyboard" | "input-hotkeys" | "osk" | "charmap" => 0xE765,
            _ if r.starts_with("time") => 0xE787,
            _ if r.starts_with("region") || r.starts_with("inet") => 0xE774,
            _ if r.starts_with("power") => 0xE83F,
            _ if r.starts_with("firewall") || r == "wf.msc" || r == "uac" || r == "bitlocker" || r == "security-maintenance" || r == "tpm.msc" || r == "secpol.msc" => 0xEA18,
            "ncpa.cpl" | "net-center" | "mstsc" => 0xE968,
            "useraccounts" | "netplwiz" | "lusrmgr.msc" => 0xE77B,
            "credentials" | "cred-windows" | "keymgr" | "certmgr.msc" | "certlm.msc" => 0xE8D7,
            "diskmgmt.msc" | "cleanmgr" | "dfrgui" | "storagespaces" => 0xEDA2,
            "color" | "dccw" | "cleartype" => 0xE790,
            "print-server" | "devices-printers" | "printmanagement.msc" => 0xE749,
            "appwiz.cpl" | "winfeatures" => 0xE71D,
            _ if r.starts_with("folders") || r.ends_with("-folder") => 0xE8B7,
            "rstrui" | "recoverydrive" | "recovery-cpl" | "backup7" | "filehistory" => 0xE777,
            "joy" => 0xE7FC,
            _ => 0xE90F,
        };
        return Some(g);
    }
    let p = id.trim_start_matches("ms-settings:");
    let g = match p {
        "display" | "display-advanced" | "project" | "screenrotation" | "display-hdr" => 0xE7F4,
        "display-advancedgraphics" | "display-advancedgraphics-default" => 0xF211,
        "nightlight" => 0xE708,
        _ if p.starts_with("sound") || p == "apps-volume" || p == "easeofaccess-audio" => 0xE767,
        "notifications" | "quiethours" | "focus" => 0xE7E7,
        _ if p.starts_with("batterysaver") || p == "powersleep" || p == "energyrecommendations" => 0xE83F,
        _ if p.starts_with("storage") || p == "disksandvolumes" || p == "savelocations" => 0xEDA2,
        "multitasking" => 0xE7C4,
        "activation" => 0xE8D7,
        "troubleshoot" => 0xE90F,
        "recovery" => 0xE777,
        "remotedesktop" => 0xE8AF,
        "clipboard" | "cliphistory" => 0xE77F,
        "about" | "system" | "systemcomponents" => 0xE946,
        "bluetooth" => 0xE702,
        "printers" => 0xE749,
        "mousetouchpad" | "devices-touchpad" | "easeofaccess-mouse" | "easeofaccess-mousepointer" => 0xE962,
        "camera" | "privacy-webcam" => 0xE722,
        _ if p.starts_with("network") || p == "datausage" => 0xE968,
        "personalization" | "themes" | "lockscreen" | "personalization-lighting" => 0xE771,
        "personalization-background" => 0xEB9F,
        "colors" | "transparency" | "titleaccent" | "easeofaccess-colorfilter" | "easeofaccess-highcontrast" => 0xE790,
        "taskbar" | "personalization-start" | "personalization-start-places" => 0xE8A9,
        "fonts" | "easeofaccess-display" => 0xE8D2,
        "appsfeatures" | "advanced-apps" | "optionalfeatures" | "startupapps" => 0xE71D,
        "defaultapps" | "appsforwebsites" => 0xE7AC,
        _ if p.starts_with("gaming") => 0xE7FC,
        "accounts" | "yourinfo" | "emailandaccounts" | "family-group" | "otherusers" | "workplace" | "assignedaccess" => 0xE77B,
        _ if p.starts_with("signinoptions") || p == "savedpasskeys" => 0xE8D7,
        "backup" => 0xE753,
        "dateandtime" => 0xE787,
        _ if p.starts_with("region") || ["typing", "personalization-textinput", "keyboard-advanced"].contains(&p) => 0xE765,
        _ if p.starts_with("easeofaccess") => 0xE776,
        _ if p.starts_with("privacy") || ["windowsdefender", "findmydevice", "deviceencryption", "search-permissions"].contains(&p) => 0xEA18,
        "developers" => 0xE943,
        _ if p.starts_with("windowsupdate") || p == "windowsinsider" || p == "delivery-optimization" => 0xE895,
        "fileext" | "hiddenfiles" => 0xE8B7,
        "cortana-windowssearch" | "search" => 0xE721,
        _ => return None,
    };
    Some(g)
}

// ---------------------------------------------------------------------------------------------------------------
// the switches (HKCU registry; read when drawn, changed only in Mode::Apply)

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DWM: &str = r"Software\Microsoft\Windows\DWM";
const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const CLIPBOARD: &str = r"Software\Microsoft\Clipboard";

/// (key, value name, value when on, value when off, default when missing)
fn toggle_reg(id: &str) -> Option<(&'static str, &'static str, u32, u32, u32)> {
    Some(match id {
        "transparency" => (PERSONALIZE, "EnableTransparency", 1, 0, 1),
        "titleaccent" => (DWM, "ColorPrevalence", 1, 0, 0),
        "fileext" => (ADVANCED, "HideFileExt", 0, 1, 1),
        "hiddenfiles" => (ADVANCED, "Hidden", 1, 2, 2),
        "cliphistory" => (CLIPBOARD, "EnableClipboardHistory", 1, 0, 0),
        _ => return None,
    })
}

pub fn is_toggle(id: &str) -> bool {
    toggle_reg(id).is_some()
}

/// The switch's state now (None: not a switch).
pub fn toggle_state(id: &str) -> Option<bool> {
    let (key, name, on, _, def) = toggle_reg(id)?;
    let v = crate::settings::reg_dword(windows::Win32::System::Registry::HKEY_CURRENT_USER, key, name).unwrap_or(def);
    Some(v == on)
}

pub fn set_toggle(id: &str, want: bool, mode: Mode) -> Res<Value> {
    let (key, name, on, off, _) = toggle_reg(id).ok_or_else(|| format!("{id} is not a switch"))?;
    if mode == Mode::DryRun {
        return Ok(json!({"dry_run": true, "would": format!("set HKCU\\{key}\\{name} = {} ({id} {})", if want { on } else { off }, if want { "on" } else { "off" })}));
    }
    crate::settings::reg_set_dword(key, name, if want { on } else { off })?;
    match id {
        "fileext" | "hiddenfiles" => unsafe {
            // open Explorer windows draw the change at once
            use windows::Win32::UI::Shell::*;
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
            crate::settings::broadcast_setting("ShellState");
        },
        _ => crate::settings::broadcast_setting("ImmersiveColorSet"),
    }
    Ok(json!({id: want}))
}

/// The second line of a setting's row: where it lands, and a switch's state.
pub fn detail(id: &str) -> Option<String> {
    let s = find(id)?;
    Some(match toggle_state(id) {
        Some(on) => format!("Setting · {}", if on { "On" } else { "Off" }),
        None if id.starts_with(crate::netadapt::PREFIX) => "Network · adapter Properties; TCP/IPv4 (IP, DNS) is one double-click away".to_string(),
        None if id == "net:dns" => "Settings · the Ethernet or Wi-Fi page (DNS server assignment › Edit)".to_string(),
        None if id.starts_with("windowsdefender:") => "Windows Security".to_string(),
        None => match tool(s.id) {
            Some(t) => format!("Windows tool · {}", t.opens),
            None => format!("Settings · {}", section(id)),
        },
    })
}

/// %VAR% parts of a command, expanded.
pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        let Some(b) = rest[a + 1..].find('%') else { break };
        let name = &rest[a + 1..a + 1 + b];
        out.push_str(&rest[..a]);
        match std::env::var(name) {
            Ok(v) if !name.is_empty() => out.push_str(&v),
            _ => out.push_str(&rest[a..a + b + 2]),
        }
        rest = &rest[a + b + 2..];
    }
    out.push_str(rest);
    out
}

/// The command line a tool runs (for dry runs and the probe).
pub fn command_line(t: &Tool) -> String {
    let what = if t.args.is_empty() { expand(t.file) } else { format!("{} {}", expand(t.file), expand(t.args)) };
    if t.verb == "runas" { format!("run as admin {what}") } else { format!("run {what}") }
}

/// Start a tool. `want_process`: return the started process (the probe closes it), when Windows gives one.
pub fn launch(t: &Tool, want_process: bool) -> Res<Option<windows::Win32::Foundation::HANDLE>> {
    use windows::Win32::UI::Shell::*;
    let (file, args, verb) = (wide(&expand(t.file)), wide(&expand(t.args)), wide(t.verb));
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | if want_process { SEE_MASK_NOCLOSEPROCESS } else { SEE_MASK_DEFAULT },
        lpVerb: windows::core::PCWSTR(verb.as_ptr()),
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        lpParameters: if t.args.is_empty() { windows::core::PCWSTR::null() } else { windows::core::PCWSTR(args.as_ptr()) },
        nShow: windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut sei) }.map_err(|e| format!("could not open {}: {}", t.s.en, e.message()))?;
    Ok((!sei.hProcess.is_invalid() && !sei.hProcess.0.is_null()).then_some(sei.hProcess))
}

/// Open a page, a tool or an adapter's dialog (the row's Enter, or ↗ next to a switch).
pub fn open(id: &str, mode: Mode) -> Res<Value> {
    if let Some(name) = id.strip_prefix(crate::netadapt::PREFIX) {
        return crate::netadapt::open_properties(name, mode);
    }
    if id == "net:dns" {
        return crate::settings::open_uri(crate::netadapt::dns_page(), mode);
    }
    let s = find(id).ok_or_else(|| format!("unknown setting {id}"))?;
    if s.uri.starts_with("ms-settings:") {
        return crate::settings::open_uri(s.uri, mode);
    }
    if s.uri.starts_with("windowsdefender:") {
        if mode == Mode::DryRun {
            return Ok(json!({"dry_run": true, "would": format!("open {}", s.uri)}));
        }
        let w = wide(s.uri);
        let r = unsafe { windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::w!("open"), windows::core::PCWSTR(w.as_ptr()), windows::core::PCWSTR::null(), windows::core::PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL) };
        return if r.0 as isize > 32 { Ok(json!({"opened": s.uri})) } else { Err(format!("could not open {}", s.uri)) };
    }
    let t = tool(s.id).ok_or_else(|| format!("{id} has no command"))?;
    if mode == Mode::DryRun {
        return Ok(json!({"dry_run": true, "would": command_line(t)}));
    }
    if let Some(h) = launch(t, false)? {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(h);
        }
    }
    Ok(json!({"opened": s.uri}))
}

/// Enter on a setting from this catalogue: a switch flips (or follows "on"/"off" typed in the query), anything
/// else opens. `open_page`: Ctrl+Enter / ↗ opens a switch's page instead.
pub fn act(id: &str, query: &str, open_page: bool, mode: Mode) -> Res<Value> {
    let s = find(id).ok_or_else(|| format!("unknown setting {id}"))?;
    if open_page || !is_toggle(id) {
        let page = if is_toggle(id) { s.uri } else { s.id };
        return open(page, mode);
    }
    let on_word = query.split_whitespace().any(|w| w.eq_ignore_ascii_case("on") || w == "روشن");
    let off_word = query.split_whitespace().any(|w| w.eq_ignore_ascii_case("off") || w == "خاموش");
    let cur = toggle_state(id).unwrap_or(false);
    set_toggle(id, if on_word { true } else if off_word { false } else { !cur }, mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_unique_and_valid() {
        let mut ids: Vec<&str> = all().map(|s| s.id).chain(crate::settings::CATALOG.iter().map(|s| s.id)).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate id");
        for s in all() {
            assert!(["ms-settings:", "run:", "windowsdefender:", "net:"].iter().any(|p| s.uri.starts_with(p)), "{}", s.id);
            assert!(!s.fa.is_empty() && !s.en.is_empty());
            assert!(find(s.uri).is_some(), "the page of {} is not in the list", s.id);
        }
        for t in TOOLS {
            assert!(t.s.id.starts_with("run:") && !t.file.is_empty() && !t.opens.is_empty(), "{}", t.s.id);
            assert!(t.verb == "open" || t.verb == "runas");
        }
        assert!(PAGES.len() >= 170, "{}", PAGES.len());
        assert!(TOOLS.len() >= 100, "{}", TOOLS.len());
    }
    #[test]
    fn personalize_finds_personalization() {
        for q in ["personalize", "Personalise", "شخصی سازی", "شخصی‌سازی", "personalization settings", "customize"] {
            let v = search(q, 3);
            assert_eq!(v.first().map(|h| h.target.as_str()), Some("ms-settings:personalization"), "{q}: {v:?}");
        }
    }
    #[test]
    fn english_persian_and_synonyms() {
        let top = |q: &str| search(q, 1).first().map(|h| h.target.clone()).unwrap_or_default();
        assert_eq!(top("wallpaper"), "ms-settings:personalization-background");
        assert_eq!(top("پس زمینه"), "ms-settings:personalization-background");
        assert_eq!(top("change wallpaper"), "ms-settings:personalization-background");
        assert_eq!(top("تنظیمات صفحه قفل"), "ms-settings:lockscreen");
        assert_eq!(top("device manager"), "run:devmgmt.msc");
        assert_eq!(top("مدیریت دستگاه"), "run:devmgmt.msc");
        assert_eq!(top("startup apps"), "ms-settings:startupapps");
        assert_eq!(top("uninstall"), "ms-settings:appsfeatures");
        assert_eq!(top("hidden files"), "hiddenfiles");
        assert_eq!(top("environment variables"), "run:envvars");
        assert_eq!(top("notify"), "ms-settings:notifications");
        // «تقویم» is answered in place (answers.rs); only the calendar permission page may show
        assert!(search("تقویم", 3).iter().all(|h| h.target == "ms-settings:privacy-calendar"));
        // a sentence finds nothing by stray letters
        assert!(search("a game I had in", 3).is_empty(), "{:?}", search("a game I had in", 3));
    }
    /// The final page for what people type (Sajjad 2026-12-02: «متغیرهای سیستم یا dns و ...»), both languages.
    pub const DEEP: &[(&str, &str)] = &[
        ("متغیرهای سیستم", "run:envvars"),
        ("متغیر محیطی", "run:envvars"),
        ("environment variables", "run:envvars"),
        ("path variable", "run:envvars"),
        ("virtual memory", "run:sys-virtualmem"),
        ("page file", "run:sys-virtualmem"),
        ("حافظه مجازی", "run:sys-virtualmem"),
        ("visual effects best performance", "run:sys-perf"),
        ("proxy", "ms-settings:network-proxy"),
        ("پروکسی", "ms-settings:network-proxy"),
        ("lan settings", "run:inet-connections"),
        ("hosts", "run:hosts"),
        ("فایل هاست", "run:hosts"),
        ("computer name", "run:sys-name"),
        ("تغییر نام کامپیوتر", "run:sys-name"),
        ("restore point", "run:sys-protection"),
        ("نقطه بازیابی", "run:sys-protection"),
        ("system restore", "run:rstrui"),
        ("fast startup", "run:power-buttons"),
        ("هایبرنیت", "run:power-buttons"),
        ("power plan", "run:powercfg.cpl"),
        ("processor power management", "run:power-advanced"),
        ("recording devices", "run:sound-rec"),
        ("ضبط صدا", "run:sound-rec"),
        ("system sounds", "run:sound-scheme"),
        ("صدای میکروفون", "ms-settings:sound-defaultinputproperties"),
        ("mouse acceleration", "run:mouse-options"),
        ("شتاب ماوس", "run:mouse-options"),
        ("cursor scheme", "run:mouse-pointers"),
        ("key repeat", "run:keyboard"),
        ("alt shift", "run:input-hotkeys"),
        ("میانبر تغییر زبان", "run:input-hotkeys"),
        ("time server", "run:time-internet"),
        ("non-unicode", "run:region-admin"),
        ("زبان برنامه‌های غیر یونیکد", "run:region-admin"),
        ("folder options", "run:folders"),
        ("show hidden files", "hiddenfiles"),
        ("credential manager", "run:credentials"),
        ("windows credentials", "run:cred-windows"),
        ("group policy", "run:gpedit.msc"),
        ("گروپ پالیسی", "run:gpedit.msc"),
        ("certificates", "run:certmgr.msc"),
        ("services", "run:services.msc"),
        ("سرویس‌ها", "run:services.msc"),
        ("registry", "run:regedit.exe"),
        ("رجیستری", "run:regedit.exe"),
        ("safe mode", "run:msconfig"),
        ("سیف مود", "run:msconfig"),
        ("bios version", "run:msinfo32"),
        ("disk cleanup", "run:cleanmgr"),
        ("defrag", "run:dfrgui"),
        ("windows features", "run:winfeatures"),
        ("wsl", "run:winfeatures"),
        ("uac", "run:uac"),
        ("auto login", "run:netplwiz"),
        ("ورود خودکار", "run:netplwiz"),
        ("open port", "run:wf.msc"),
        ("باز کردن پورت", "run:wf.msc"),
        ("allow app through firewall", "run:firewall-apps"),
        ("firewall", "run:firewall"),
        ("فایروال", "run:firewall"),
        ("real-time protection", "windowsdefender://threatsettings"),
        ("quick scan", "windowsdefender://threat"),
        ("memory integrity", "windowsdefender://devicesecurity"),
        ("network adapters", "run:ncpa.cpl"),
        ("کارت شبکه", "run:ncpa.cpl"),
        ("advanced sharing", "ms-settings:network-advancedsharing"),
        ("indexing options", "run:indexing"),
        ("blue screen", "run:sys-startup"),
        ("dep", "run:sys-dep"),
        ("ram test", "run:mdsched"),
        ("تست رم", "run:mdsched"),
        ("winver", "run:winver"),
        ("startup folder", "run:startup-folder"),
        ("temp", "run:temp-folder"),
        ("tls", "run:inet-advanced"),
        ("bitlocker", "run:bitlocker"),
        ("بیت لاکر", "run:bitlocker"),
        ("uninstall update", "ms-settings:windowsupdate-uninstallupdates"),
        ("date format", "ms-settings:regionformatting"),
        ("refresh rate", "ms-settings:display-advanced"),
        ("hdr", "ms-settings:display-hdr"),
    ];
    #[test]
    fn deep_pages_first() {
        let mut bad = vec![];
        for (q, want) in DEEP {
            let v = search(q, 3);
            if v.first().map(|h| h.target.as_str()) != Some(*want) {
                bad.push(format!("{q}: want {want}, got {:?}", v.iter().map(|h| (&h.target, h.score)).collect::<Vec<_>>()));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    #[test]
    fn dns_and_ip_find_the_adapters() {
        let ads = crate::netadapt::list();
        for q in ["dns", "ip", "ipv4", "آی پی", "دی ان اس", "dns server", "static ip", "آی‌پی"] {
            let v = search(q, 5);
            let top = v.first().map(|h| h.target.clone()).unwrap_or_default();
            match ads.first() {
                Some(a) => assert_eq!(top, format!("{}{}", crate::netadapt::PREFIX, a.name), "{q}: {v:?}"),
                // no adapter on this PC: the DNS row or the network page
                None => assert!(top == "net:dns" || top.starts_with("ms-settings:network"), "{q}: {v:?}"),
            }
        }
        // the plain DNS row is always offered too
        assert!(search("change dns", 8).iter().any(|h| h.target == "net:dns"));
    }
    #[test]
    fn titles_follow_the_query_language() {
        assert_eq!(search("رنگ", 1)[0].title, "رنگ‌ها");
        assert_eq!(search("colors", 1)[0].title, "Colors");
    }
    #[test]
    fn switches_are_dry_in_tests() {
        for t in TOGGLES {
            assert!(toggle_state(t.id).is_some());
            let r = set_toggle(t.id, true, Mode::DryRun).unwrap();
            assert_eq!(r["dry_run"], true);
            let r = act(t.id, "x off", false, Mode::DryRun).unwrap();
            assert!(r["would"].as_str().unwrap().contains("off"));
        }
        assert_eq!(open("run:devmgmt.msc", Mode::DryRun).unwrap()["would"], "run mmc.exe devmgmt.msc");
        assert_eq!(open("ms-settings:display", Mode::DryRun).unwrap()["dry_run"], true);
        assert!(act("ms-settings:display", "", false, Mode::DryRun).is_ok());
    }
    #[test]
    fn every_row_opens_dry() {
        for s in all() {
            let r = act(s.id, "", true, Mode::DryRun).unwrap_or_else(|e| panic!("{}: {e}", s.id));
            assert_eq!(r["dry_run"], true, "{}", s.id);
        }
        assert_eq!(open("run:envvars", Mode::DryRun).unwrap()["would"], "run rundll32.exe sysdm.cpl,EditEnvironmentVariables");
        assert_eq!(open("run:envvars-admin", Mode::DryRun).unwrap()["would"], "run as admin rundll32.exe sysdm.cpl,EditEnvironmentVariables");
        assert_eq!(open("run:sound-rec", Mode::DryRun).unwrap()["would"], "run rundll32.exe shell32.dll,Control_RunDLL mmsys.cpl,,1");
        assert_eq!(open("run:inet-connections", Mode::DryRun).unwrap()["would"], "run rundll32.exe shell32.dll,Control_RunDLL inetcpl.cpl,,4");
        assert_eq!(open("run:folders-view", Mode::DryRun).unwrap()["would"], "run rundll32.exe shell32.dll,Options_RunDLL 7");
        let hosts = open("run:hosts", Mode::DryRun).unwrap()["would"].as_str().unwrap().to_lowercase();
        assert!(hosts.starts_with("run notepad.exe ") && hosts.ends_with(r"\system32\drivers\etc\hosts") && !hosts.contains('%'), "{hosts}");
        assert!(open("net:ip:Wi-Fi", Mode::DryRun).unwrap()["would"].as_str().unwrap().contains("Wi-Fi"));
        assert!(open("net:dns", Mode::DryRun).unwrap()["would"].as_str().unwrap().starts_with("open ms-settings:network-"));
        assert_eq!(open("windowsdefender://threat", Mode::DryRun).unwrap()["would"], "open windowsdefender://threat");
        // every row has a second line that says where it lands
        for s in all() {
            assert!(detail(s.id).is_some_and(|d| !d.is_empty()), "{}", s.id);
        }
    }
}
