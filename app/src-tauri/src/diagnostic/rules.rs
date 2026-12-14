//! Evidence must be a literal from these tables. No log-derived names or text
//! may be formatted into an explanation, a recommendation or an export.
use serde::Serialize;

#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Confidence {
    Confirmed,
    Possible,
    Unknown,
}
#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Action {
    Repair,
    Mods,
    Settings,
    Check,
    None,
}
use Action::{Check, Mods, Repair, Settings};
use Confidence::{Confirmed, Possible, Unknown};

#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
pub(super) struct Hint {
    pub title: &'static str,
    pub confidence: Confidence,
    pub cause: &'static str,
    pub evidence: &'static str,
    pub detail: &'static str,
    pub action: Action,
}

impl Hint {
    fn new(
        title: &'static str,
        confidence: Confidence,
        cause: &'static str,
        evidence: &'static str,
        detail: &'static str,
        action: Action,
    ) -> Self {
        Self {
            title,
            confidence,
            cause,
            evidence,
            detail,
            action,
        }
    }
}

// A RedTick error may occur before Java has opened latest.log. Map it to a
// known explanation immediately. Never retain the supplied error or a path.
pub(super) fn preparation(reason: &str) -> Hint {
    if reason.starts_with("此游戏版本需要 Java") {
        Hint::new(
            "Java 版本不匹配",
            Confirmed,
            "实例使用的 Java 主版本与游戏要求不同。",
            "启动检查未通过 Java 版本匹配",
            "检查实例是否继承全局设置，将对应的 Java 选项改为自动匹配。",
            Settings,
        )
    } else if reason.starts_with("缺少 Java")
        || reason.starts_with("独立 Java 版本")
        || reason.starts_with("独立 Java 尚未")
    {
        Hint::new(
            "独立 Java 未通过检查",
            Possible,
            "运行环境可能缺失、文件被改动或架构不符。",
            "独立 Java 校验未通过",
            "打开校验与修复，核对实例所需的 Java 版本后再决定是否安装。",
            Repair,
        )
    } else if reason.contains("内存不足") {
        Hint::new(
            "可用内存不足",
            Confirmed,
            "当前可分配给游戏的内存低于启动要求。",
            "启动前内存预算不足",
            "先关闭其他占用内存的应用，核对内存上限后再试。",
            Settings,
        )
    } else if reason.contains("模组")
        || reason.contains("资源中心")
        || reason.contains("资源安装中断")
    {
        Hint::new(
            "资源检查未通过",
            Possible,
            "资源文件可能被改动或上一次安装未完成。",
            "启动前资源检查失败",
            "检查资源管理中的已安装文件和未完成任务，避免手动删改资源清单。",
            Mods,
        )
    } else if reason.contains("文件缺失或校验失败") {
        Hint::new(
            "游戏文件检查未通过",
            Confirmed,
            "客户端或依赖文件缺失，或与清单不符。",
            "启动前文件校验失败",
            "打开校验与修复，确认版本后再补齐游戏文件。",
            Repair,
        )
    } else if [
        "正在运行游戏或处理文件",
        "路径",
        "权限",
        "目录",
        "链接",
        "占用",
    ]
    .iter()
    .any(|marker| reason.contains(marker))
    {
        Hint::new(
            "实例文件无法访问",
            Possible,
            "可能存在目录缺失、占用、不受支持的路径或访问受限。",
            "启动时目录或文件检查未通过",
            "关闭占用程序，检查原目录、剩余空间和读取权限。保留锁文件及存档。",
            Action::None,
        )
    } else {
        Hint::new(
            "启动流程未完成",
            Unknown,
            "现有记录不足以定位原因。",
            "启动器未取得正常的进程结果",
            "查看启动时的提示，确认实例可用后运行启动检查。",
            Check,
        )
    }
}

pub(super) fn unknown_exit() -> Hint {
    Hint::new(
        "游戏进程异常退出",
        Unknown,
        "退出码本身不能说明是哪一个组件出错。",
        "游戏进程返回非零退出码",
        "先运行启动检查。如仍然复现，请核对近期改动和本机崩溃报告。",
        Check,
    )
}

pub(super) fn analyze(raw: &str) -> Vec<Hint> {
    let mut text = String::with_capacity(raw.len());
    // Ignore chat, Realms probes and diagnostic settings such as
    // -XX:+HeapDumpOnOutOfMemoryError. They do not establish a failure.
    for line in raw.to_ascii_lowercase().lines() {
        if !line.is_empty()
            && !line.contains("[chat]")
            && !line.contains("realms")
            && !line.contains("onoutofmemoryerror")
            && !line.contains("jvm flags:")
        {
            text.push_str(line);
            text.push('\n');
        }
    }
    let mut hints = Vec::new();
    let mut rule = |patterns: &'static [&'static str], title, confidence, cause, detail, action| {
        if let Some(&evidence) = patterns.iter().find(|&&key| text.contains(key)) {
            hints.push(Hint::new(
                title, confidence, cause, evidence, detail, action,
            ));
            true
        } else {
            false
        }
    };
    rule(
        &[
            "unsupportedclassversionerror",
            "unsupported major.minor",
            "compiled by a more recent version",
        ],
        "Java 字节码版本不兼容",
        Confirmed,
        "当前运行环境不能加载该版本的类文件。",
        "核对游戏和模组支持的 Java 版本，确认实例是否继承全局设置。",
        Settings,
    );
    rule(
        &[
            "can't load amd 64-bit .dll on a ia 32-bit platform",
            "can't load ia 32-bit .dll on a amd 64-bit platform",
            "can't load amd 64-bit .dll on a arm 64-bit platform",
            "wrong elf class",
            "not a valid win32 application",
            "不是有效的 win32 应用程序",
        ],
        "本机库无法加载",
        Possible,
        "Java 与本机库的架构可能不同，也可能是库文件损坏。",
        "先校验独立 Java 和游戏文件，再检查模组是否支持当前系统架构。",
        Repair,
    );
    rule(
        &[
            "unrecognized vm option",
            "unrecognized option:",
            "invalid maximum heap size",
            "invalid initial heap size",
            "initial heap size set to a larger value than the maximum heap size",
            "improperly specified vm option",
        ],
        "JVM 拒绝启动参数",
        Confirmed,
        "传入的参数不受支持或数值无效。",
        "核对初始内存和上限，恢复有效的实例配置后运行启动检查。",
        Settings,
    );
    rule(
        &[
            "outofmemoryerror",
            "gc overhead limit exceeded",
            "java heap space",
        ],
        "Java 报告内存不足",
        Confirmed,
        "Java 无法继续分配所需内存，具体内存区域需进一步确认。",
        "核对内存上限和系统余量，关闭高占用程序。若使用大型资源包，可先停用后复测。",
        Settings,
    );
    rule(
        &[
            "could not reserve enough space",
            "native memory allocation",
            "os::commit_memory",
            "insufficient memory for the java runtime environment",
        ],
        "系统内存分配失败",
        Possible,
        "可用内存或虚拟内存可能不足，堆上限也可能过高。",
        "关闭占用内存的程序，适当降低实例内存上限，给系统留出空间。",
        Settings,
    );

    let missing = rule(
        &[
            "missing mandatory dependencies",
            "which is missing!",
            "which is missing.",
            "missing required mod",
            "requires missing",
            "missing dependency",
            "is not installed!",
        ],
        "缺少模组前置",
        Possible,
        "加载器未找到依赖的模组，前置也可能已停用。",
        "在资源管理中检查依赖，核对必需项和目标版本，再确认是否安装。",
        Mods,
    );
    let version = rule(
        &[
            "but only the wrong version is present",
            "but only the wrong versions are present",
            "but a different version is present",
            "but only the wrong version",
            "but the game is running",
            "requires minecraft",
            "incompatible with minecraft",
            "is for an older version of",
        ],
        "模组版本可能不匹配",
        Possible,
        "游戏、加载器或前置版本可能超出模组支持范围。",
        "检查模组详情的游戏版本、加载器和依赖范围。保留现有文件，先预览兼容版本。",
        Mods,
    );
    let conflict = rule(
        &[
            "is incompatible with",
            "conflicts with",
            "breaks mod",
            "duplicate mods found",
            "duplicatemodsexception",
            "duplicate mod id",
        ],
        "模组冲突或重复",
        Possible,
        "日志出现不兼容声明或重复的模组标识。",
        "核对依赖报告，在备份后逐个停用冲突项并复测。",
        Mods,
    );
    if !missing && !version && !conflict {
        rule(
            &[
                "incompatible mods found",
                "modresolutionexception",
                "mod resolution failed",
            ],
            "加载器未能解析模组",
            Possible,
            "可能存在不兼容或不完整的依赖。",
            "检查模组依赖报告和近期更新，优先核对必需前置。",
            Mods,
        );
    }
    rule(
        &[
            "mixinapplyerror",
            "mixintransformererror",
            "invalidmixinexception",
            "injectionerror",
        ],
        "模组注入失败",
        Possible,
        "模组可能同时改动了同一处代码，或与当前版本不兼容。",
        "核对最近变更的模组，备份后逐组停用复测。",
        Mods,
    );
    rule(
        &[
            "glfw error 65542",
            "glfw error 65543",
            "failed to create window",
            "opengl is not supported",
            "wgl: the driver",
            "does not support opengl",
        ],
        "图形环境初始化失败",
        Possible,
        "显卡驱动、OpenGL 支持或窗口参数可能不满足要求。",
        "检查显卡厂商提供的驱动和游戏版本要求，先尝试默认窗口并停用光影。",
        Settings,
    );
    rule(
        &[
            "zipexception",
            "invalid or corrupt jarfile",
            "zip end header not found",
            "invalid loc header",
            "hash mismatch",
            "checksum mismatch",
        ],
        "文件完整性异常",
        Possible,
        "游戏文件或第三方压缩包可能损坏或不完整。",
        "先校验并修复游戏文件。若仍复现，请检查最近下载的模组。",
        Repair,
    );
    rule(
        &[
            "classnotfoundexception",
            "noclassdeffounderror",
            "could not find or load main class",
        ],
        "找不到运行所需的类",
        Possible,
        "游戏依赖缺失、模组前置不完整或类加载失败。",
        "先校验游戏文件，再核对已启用的模组及其前置依赖。",
        Repair,
    );
    rule(
        &[
            "unknownhostexception",
            "connectexception",
            "sockettimeoutexception",
            "connection timed out",
            "connection refused",
            "sslhandshakeexception",
            "network is unreachable",
            "connection reset by peer",
        ],
        "网络连接失败",
        Possible,
        "请求可能遇到域名解析、连接、证书或服务端异常。",
        "核对网络和系统时间，确认相关服务可用后再试。网络报错也可能来自可选服务。",
        Action::None,
    );
    rule(
        &[
            "disk full",
            "no space left on device",
            "not enough space on the disk",
            "磁盘空间不足",
        ],
        "磁盘空间不足",
        Confirmed,
        "写入文件时系统报告空间不足。",
        "检查游戏盘和临时目录的剩余空间，保留世界和备份。",
        Action::None,
    );
    rule(
        &[
            "accessdeniedexception",
            "access is denied",
            "permission denied",
            "拒绝访问",
            "used by another process",
            "session.lock: already locked",
            "file is locked",
        ],
        "文件被占用或访问受限",
        Possible,
        "文件可能被另一进程占用，或当前用户缺少访问权限。",
        "先退出其他游戏进程，检查目录权限。请勿删除世界锁文件。",
        Action::None,
    );
    rule(
        &[
            "invalidpathexception",
            "nosuchfileexception",
            "pathnotfoundexception",
            "the system cannot find the path specified",
            "系统找不到指定的路径",
            "filename or extension is too long",
        ],
        "路径不存在或不受支持",
        Possible,
        "目录可能被移动，或文件路径过长、包含不支持的字符。",
        "核对实例所在磁盘和目录，找回原目录后再试，避免覆盖原存档。",
        Action::None,
    );
    rule(
        &[
            "failed to verify username",
            "invalid session",
            "invalidcredentials",
            "authentication servers are down",
        ],
        "登录会话异常",
        Possible,
        "在线登录会话可能失效，或验证服务暂不可用。",
        "核对服务状态与账号权限。不要把密码或验证码发送给他人。",
        Action::None,
    );
    rule(
        &[
            "a fatal error has been detected by the java runtime environment",
            "exception_access_violation",
            "sigsegv",
        ],
        "Java 进程出现本机错误",
        Possible,
        "可能涉及显卡驱动、Java 或第三方本机库，单凭异常代码不能直接定位。",
        "先校验 Java 和游戏文件，再核对驱动及近期安装的模组。",
        Repair,
    );
    hints
}
