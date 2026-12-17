import QtQuick
import qs.Commons
import qs.Commons as Commons

// Safe plain-text label: prevents QML AutoText from interpreting untrusted
// sysfs, process, Wi-Fi SSID, or Bluetooth device strings as rich HTML.
Text {
  textFormat: Text.PlainText
  color: Commons.Color.popups.text
  font.family: Style.font.family
  font.pixelSize: Style.font.body
  elide: Text.ElideRight
}
