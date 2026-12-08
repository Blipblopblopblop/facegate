use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(QmlModule::new("io.github.facegate").qml_files([
        "qml/Main.qml",
        "qml/EnrollPage.qml",
        "qml/ProgressRing.qml",
    ]))
    .qt_module("Widgets")
    .include_dir("cpp")
    .files(["src/bridge.rs"])
    .build();
}
