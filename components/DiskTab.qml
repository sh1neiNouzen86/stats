import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import "Format.js" as Fmt

ColumnLayout {
  id: root
  property var disk: ({})
  property var readHistory: []
  property var writeHistory: []
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)

  spacing: Style.space(8)

  RowLayout {
    Layout.fillWidth: true
    PlainText {
      text: root.strings ? root.strings.t("tab.disk") : "Disk"
      font.bold: true
      font.pixelSize: Style.font.subtitle
    }
    Item { Layout.fillWidth: true }
    PlainText {
      text: "R " + Fmt.formatSpeed(root.disk.read_bytes_per_sec) + " · W " + Fmt.formatSpeed(root.disk.write_bytes_per_sec)
      color: Commons.Color.accent
      font.bold: true
      font.pixelSize: Style.font.bodySmall
    }
  }

  Sparkline {
    Layout.fillWidth: true
    values: root.readHistory
    secondaryValues: root.writeHistory
    autoScale: true
  }

  // Storage thermals (NVMe Composite + Apple SMC NAND Flash)
  RowLayout {
    visible: root.disk.nvme_temp_c !== null || root.disk.nand_temp_c !== null
    Layout.fillWidth: true
    spacing: Style.space(8)

    PlainText {
      visible: root.disk.nvme_temp_c !== null && root.disk.nvme_temp_c !== undefined
      text: "NVMe: " + Commons.I18n.formatNumber(Number(root.disk.nvme_temp_c || 0), 1) + " °C"
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }
    PlainText {
      visible: root.disk.nand_temp_c !== null && root.disk.nand_temp_c !== undefined
      text: "NAND Flash: " + Commons.I18n.formatNumber(Number(root.disk.nand_temp_c || 0), 1) + " °C"
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }
    Item { Layout.fillWidth: true }
    PlainText {
      text: Math.round(Number(root.disk.read_iops || 0) + Number(root.disk.write_iops || 0)) + " IOPS"
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }
  }

  PlainText {
    text: root.strings ? root.strings.t("disk.mounts") : "Mounted Volumes"
    color: root.muted
    font.pixelSize: Style.font.bodySmall
    font.bold: true
  }

  ColumnLayout {
    Layout.fillWidth: true
    spacing: Style.space(6)

    Repeater {
      model: root.disk.mounts || []
      delegate: Rectangle {
        required property var modelData
        Layout.fillWidth: true
        implicitHeight: mCol.implicitHeight + Style.space(10)
        radius: Math.min(6, Style.cornerRadius)
        color: root.panelBg

        ColumnLayout {
          id: mCol
          anchors.fill: parent
          anchors.margins: Style.space(5)
          spacing: Style.space(3)

          RowLayout {
            Layout.fillWidth: true
            PlainText {
              text: String(modelData.mount_point || "/") + " (" + String(modelData.fs_type || "") + ")"
              font.bold: true
              font.pixelSize: Style.font.bodySmall
              Layout.fillWidth: true
            }
            PlainText {
              text: Fmt.formatBytes(modelData.used_bytes) + " / " + Fmt.formatBytes(modelData.total_bytes)
              color: root.muted
              font.pixelSize: Style.font.bodySmall
            }
          }

          MetricBar {
            Layout.fillWidth: true
            value: Number(modelData.used_pct || 0)
            fillColor: Number(modelData.used_pct || 0) >= 90 ? Commons.Color.urgent : Commons.Color.accent
          }
        }
      }
    }
  }

  // Top Disk I/O processes
  PlainText {
    visible: (root.disk.top_io_processes || []).length > 0
    text: "Top Disk I/O"
    color: root.muted
    font.pixelSize: Style.font.bodySmall
    font.bold: true
  }

  ColumnLayout {
    visible: (root.disk.top_io_processes || []).length > 0
    Layout.fillWidth: true
    spacing: Style.space(3)
    Repeater {
      model: (root.disk.top_io_processes || []).slice(0, 4)
      delegate: RowLayout {
        required property var modelData
        Layout.fillWidth: true
        PlainText {
          Layout.fillWidth: true
          text: String(modelData.name || "")
          font.pixelSize: Style.font.bodySmall
        }
        PlainText {
          text: "R " + Fmt.formatCompactSpeed(modelData.read_bytes_per_sec) + " W " + Fmt.formatCompactSpeed(modelData.write_bytes_per_sec)
          color: Commons.Color.accent
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }
}
