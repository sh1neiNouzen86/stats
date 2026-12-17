import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import "Format.js" as Fmt

ColumnLayout {
  id: root
  property var battery: ({})
  property var powerHistory: []
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)

  spacing: Style.space(8)

  RowLayout {
    Layout.fillWidth: true
    PlainText {
      text: root.battery.present
            ? (String(root.battery.status || "Battery")
               + (root.battery.time_to_empty_mins ? (" · " + Fmt.formatMinutes(root.battery.time_to_empty_mins))
                 : root.battery.time_to_full_mins ? (" · " + Fmt.formatMinutes(root.battery.time_to_full_mins))
                 : ""))
            : (root.strings ? root.strings.t("battery.unavailable") : "No battery")
      font.bold: true
      font.pixelSize: Style.font.subtitle
      Layout.fillWidth: true
    }
    PlainText {
      visible: !!root.battery.present
      text: Math.round(Number(root.battery.capacity_pct || 0)) + "%"
      color: Number(root.battery.capacity_pct || 0) <= 15 && !root.battery.ac_online
             ? Commons.Color.urgent : Commons.Color.accent
      font.bold: true
      font.pixelSize: Style.font.subtitle
    }
  }

  MetricBar {
    visible: !!root.battery.present
    Layout.fillWidth: true
    value: Number(root.battery.capacity_pct || 0)
    fillColor: Number(root.battery.capacity_pct || 0) <= 15 && !root.battery.ac_online
               ? Commons.Color.urgent : Commons.Color.accent
  }

  GridLayout {
    visible: !!root.battery.present
    Layout.fillWidth: true
    columns: 2
    columnSpacing: Style.space(8)
    rowSpacing: Style.space(6)

    Repeater {
      model: [
        { k: root.strings ? root.strings.t("battery.health") : "Health",
          v: Commons.I18n.formatNumber(Number(root.battery.health_pct || 0), 1) + "% · " + String(root.battery.health_status || "") },
        { k: root.strings ? root.strings.t("battery.cycles") : "Cycles",
          v: String(root.battery.cycle_count || 0) },
        { k: root.strings ? root.strings.t("battery.power") : "Battery Power",
          v: Commons.I18n.formatNumber(Number(root.battery.power_w || 0), 2) + " W (" + Number(root.battery.voltage_v || 0).toFixed(2) + " V)" },
        { k: root.strings ? root.strings.t("battery.energy") : "Energy",
          v: Number(root.battery.energy_now_wh || 0).toFixed(1) + " / " + Number(root.battery.energy_full_wh || 0).toFixed(1) + " Wh (" + Math.round(Number(root.battery.charge_now_mah || 0)) + " mAh)" },
        { k: root.strings ? root.strings.t("battery.temp") : "Temperature",
          v: root.battery.temp_c !== null && root.battery.temp_c !== undefined ? (Commons.I18n.formatNumber(Number(root.battery.temp_c), 1) + " °C") : "—" },
        { k: root.strings ? root.strings.t("battery.ac") : "AC Adapter",
          v: root.battery.ac_online
             ? (Commons.I18n.formatNumber(Number(root.battery.ac_power_w || 0), 1) + " W" + (root.battery.ac_limit_w > 0 ? (" / " + Math.round(root.battery.ac_limit_w) + " W") : ""))
             : "Unplugged" }
      ]
      delegate: Rectangle {
        required property var modelData
        Layout.fillWidth: true
        implicitHeight: bCol.implicitHeight + Style.space(10)
        radius: Math.min(6, Style.cornerRadius)
        color: root.panelBg

        ColumnLayout {
          id: bCol
          anchors.fill: parent
          anchors.margins: Style.space(5)
          spacing: 2
          PlainText {
            text: modelData.k
            color: root.muted
            font.pixelSize: Style.font.bodySmall
          }
          PlainText {
            text: modelData.v
            font.bold: true
            font.pixelSize: Style.font.bodySmall
          }
        }
      }
    }
  }

  // SMC Charge control + USB-C PD ports
  Rectangle {
    visible: !!root.battery.present
    Layout.fillWidth: true
    implicitHeight: smcCol.implicitHeight + Style.space(10)
    radius: Math.min(6, Style.cornerRadius)
    color: root.panelBg

    ColumnLayout {
      id: smcCol
      anchors.fill: parent
      anchors.margins: Style.space(5)
      spacing: Style.space(4)

      RowLayout {
        Layout.fillWidth: true
        PlainText {
          text: root.strings ? root.strings.t("battery.charge_ctrl") : "SMC Charge Control"
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
        Item { Layout.fillWidth: true }
        PlainText {
          text: String(root.battery.charge_behaviour || "auto")
                + (root.battery.charge_end_threshold !== null && root.battery.charge_end_threshold !== undefined
                   ? (" · limit " + root.battery.charge_end_threshold + "%") : "")
          font.pixelSize: Style.font.bodySmall
        }
      }

      RowLayout {
        visible: (root.battery.usb_pd_ports || []).length > 0
        Layout.fillWidth: true
        spacing: Style.space(6)
        Repeater {
          model: root.battery.usb_pd_ports || []
          delegate: Rectangle {
            required property var modelData
            Layout.fillWidth: true
            implicitHeight: pdText.implicitHeight + Style.space(6)
            radius: Math.min(4, Style.cornerRadius)
            color: modelData.online ? Util.alpha(Commons.Color.accent, 0.22) : Util.alpha(Commons.Color.popups.text, 0.08)

            PlainText {
              id: pdText
              anchors.centerIn: parent
              text: String(modelData.name) + ": " + (modelData.online ? String(modelData.usb_type || "PD") : "Idle")
              color: modelData.online ? Commons.Color.accent : root.muted
              font.pixelSize: Style.font.bodySmall
            }
          }
        }
      }
    }
  }
}
