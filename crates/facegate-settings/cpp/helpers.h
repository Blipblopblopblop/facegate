#pragma once
#include <QtGui/QGuiApplication>
#include <QtCore/QString>

// Wayland app id / desktop entry, so the window gets the right icon and name.
inline void set_desktop_file_name(const QString& name)
{
    QGuiApplication::setDesktopFileName(name);
}
