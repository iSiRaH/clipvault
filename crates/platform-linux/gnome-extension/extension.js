import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import St from 'gi://St';
import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'com.clipvault.GnomeBridge';
const OBJECT_PATH = '/com/clipvault/GnomeBridge';

const IFACE_XML = `
<node>
  <interface name="com.clipvault.GnomeBridge">
    <method name="GetClipboard">
      <arg type="s" direction="out" name="content_type"/>
      <arg type="s" direction="out" name="mime_type"/>
      <arg type="ay" direction="out" name="data"/>
    </method>
    <method name="SetClipboard">
      <arg type="s" direction="in" name="mime_type"/>
      <arg type="ay" direction="in" name="data"/>
    </method>
  </interface>
</node>`;

export default class ClipVaultClipboardBridge extends Extension {
    enable() {
        this._contentType = '';
        this._mimeType = '';
        this._data = new Uint8Array();
        this._clipboard = St.Clipboard.get_default();
        this._selection = global.display.get_selection();
        this._ownerChangedId = this._selection.connect(
            'owner-changed',
            (_selection, selectionType) => {
                if (selectionType === Meta.SelectionType.SELECTION_CLIPBOARD) {
                    this._refreshClipboard();
                }
            }
        );

        this._dbusImpl = Gio.DBusExportedObject.wrapJSObject(IFACE_XML, this);
        this._dbusImpl.export(Gio.DBus.session, OBJECT_PATH);
        this._busNameId = Gio.bus_own_name(
            Gio.BusType.SESSION,
            BUS_NAME,
            Gio.BusNameOwnerFlags.NONE,
            null,
            null,
            null
        );

        this._refreshClipboard();
    }

    disable() {
        if (this._ownerChangedId && this._selection) {
            this._selection.disconnect(this._ownerChangedId);
            this._ownerChangedId = 0;
        }
        this._selection = null;
        this._clipboard = null;

        if (this._busNameId) {
            Gio.bus_unown_name(this._busNameId);
            this._busNameId = 0;
        }
        if (this._dbusImpl) {
            this._dbusImpl.unexport();
            this._dbusImpl = null;
        }

        this._contentType = '';
        this._mimeType = '';
        this._data = new Uint8Array();
    }

    _refreshClipboard() {
        if (!this._clipboard)
            return;

        const mimes = this._clipboard.get_mimetypes(St.ClipboardType.CLIPBOARD) || [];
        if (mimes.includes('image/png')) {
            this._clipboard.get_content(
                St.ClipboardType.CLIPBOARD,
                'image/png',
                (_clipboard, bytes) => {
                    if (!bytes)
                        return;
                    const raw = bytes.get_data();
                    if (!raw || raw.length === 0)
                        return;
                    this._contentType = 'image';
                    this._mimeType = 'image/png';
                    this._data = raw;
                }
            );
            return;
        }

        this._clipboard.get_text(St.ClipboardType.CLIPBOARD, (_clipboard, text) => {
            if (!text) {
                this._contentType = '';
                this._mimeType = '';
                this._data = new Uint8Array();
                return;
            }
            this._contentType = 'text';
            this._mimeType = 'text/plain;charset=utf-8';
            this._data = new TextEncoder().encode(text);
        });
    }

    GetClipboard() {
        return [this._contentType, this._mimeType, this._data];
    }

    SetClipboard(mimeType, data) {
        if (!this._clipboard)
            return;

        if (mimeType.startsWith('text/')) {
            const text = new TextDecoder().decode(data);
            this._clipboard.set_text(St.ClipboardType.CLIPBOARD, text);
            this._contentType = 'text';
            this._mimeType = mimeType;
            this._data = data;
            return;
        }

        const bytes = GLib.Bytes.new(data);
        this._clipboard.set_content(St.ClipboardType.CLIPBOARD, mimeType, bytes);
        this._contentType = mimeType.startsWith('image/') ? 'image' : 'binary';
        this._mimeType = mimeType;
        this._data = data;
    }
}
