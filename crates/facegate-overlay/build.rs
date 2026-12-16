use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(QmlModule::new("io.github.facegate.overlay").qml_files([
        "qml/Main.qml",
        "qml/FaceGlyph.qml",
        "qml/ProgressRing.qml",
    ]))
    .include_dir("cpp")
    .files(["src/bridge.rs"])
    .build();
}
