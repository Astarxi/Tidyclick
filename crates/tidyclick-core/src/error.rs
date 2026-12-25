use serde::{Serialize, Serializer};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("需要管理员权限才能修改系统级的菜单项")]
    NeedsElevation,
    #[error("{0}")]
    NotFound(String),
    #[error("注册表操作失败：{0}")]
    Registry(String),
    #[error("读写数据文件失败：{0}")]
    Io(String),
    #[error("{0}")]
    Unsupported(String),
    /// 要撤销的项在 Tidyclick 之外又被改过，继续撤销会覆盖那次修改
    #[error("{0}")]
    Conflict(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::NeedsElevation => "needsElevation",
            Error::NotFound(_) => "notFound",
            Error::Registry(_) => "registry",
            Error::Io(_) => "io",
            Error::Unsupported(_) => "unsupported",
            Error::Conflict(_) => "conflict",
        }
    }

    /// 把注册表 API 的 io::Error 转成我们的错误：拒绝访问 = 需要管理员权限
    pub fn from_reg(e: std::io::Error, what: &str) -> Self {
        if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(5) {
            Error::NeedsElevation
        } else {
            Error::Registry(format!("{what}：{e}"))
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

/// 前端收到的是 { code, message }
impl Serialize for Error {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("Error", 2)?;
        st.serialize_field("code", self.code())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}
