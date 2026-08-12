package javax.microedition.rms;
import java.util.Hashtable;
import java.util.Vector;
// Recording stub. The RMS records are unversioned, fixed-order streams with no
// header, field count, or terminator, so the byte layout *is* the format. The
// stub retains what the game writes so a test can compare the record byte for
// byte against the port; it is in-memory only and does not persist.
public final class RecordStore {
    private static final Hashtable stores = new Hashtable();
    private static final Hashtable openCounts = new Hashtable();
    private final String name;
    private boolean open = true;

    private RecordStore(String name) { this.name = name; }

    private static Vector records(String name) {
        Vector existing = (Vector) stores.get(name);
        if (existing == null) {
            existing = new Vector();
            stores.put(name, existing);
        }
        return existing;
    }

    /** Test hook: the most recently written record of a store, or null. */
    public static byte[] lastReplacedRecord(String name) {
        Vector existing = (Vector) stores.get(name);
        if (existing == null || existing.isEmpty()) {
            return null;
        }
        return (byte[]) existing.elementAt(existing.size() - 1);
    }

    /** Test hook: forgets every store, so a scenario starts from nothing. */
    public static void resetAll() { stores.clear(); openCounts.clear(); }

    public static RecordStore openRecordStore(String name, boolean create) throws RecordStoreException {
        if (!create && !stores.containsKey(name)) {
            throw new RecordStoreNotFoundException();
        }
        records(name);
        Integer count = (Integer) openCounts.get(name);
        openCounts.put(name, Integer.valueOf(count == null ? 1 : count.intValue() + 1));
        return new RecordStore(name);
    }
    public static void deleteRecordStore(String name) throws RecordStoreException {
        Integer count = (Integer) openCounts.get(name);
        if (count != null && count.intValue() != 0) {
            throw new RecordStoreException("record store is open: " + name);
        }
        if (stores.remove(name) == null) {
            throw new RecordStoreNotFoundException();
        }
    }
    public static String[] listRecordStores() {
        if (stores.isEmpty()) {
            return null;
        }
        String[] names = new String[stores.size()];
        java.util.Enumeration keys = stores.keys();
        int index = 0;
        while (keys.hasMoreElements()) {
            names[index++] = (String) keys.nextElement();
        }
        return names;
    }
    public int addRecord(byte[] data, int offset, int length) throws RecordStoreException {
        byte[] copy = new byte[length];
        System.arraycopy(data, offset, copy, 0, length);
        Vector existing = records(name);
        existing.addElement(copy);
        return existing.size();
    }
    public void setRecord(int id, byte[] data, int offset, int length) throws RecordStoreException {
        byte[] copy = new byte[length];
        System.arraycopy(data, offset, copy, 0, length);
        records(name).setElementAt(copy, id - 1);
    }
    public byte[] getRecord(int id) throws RecordStoreException {
        Vector existing = records(name);
        if (id < 1 || id > existing.size()) {
            throw new RecordStoreException();
        }
        return (byte[]) existing.elementAt(id - 1);
    }
    public int getNumRecords() throws RecordStoreException { return records(name).size(); }
    public void closeRecordStore() throws RecordStoreNotOpenException {
        if (!open) {
            throw new RecordStoreNotOpenException();
        }
        open = false;
        Integer count = (Integer) openCounts.get(name);
        int next = count.intValue() - 1;
        if (next == 0) {
            openCounts.remove(name);
        } else {
            openCounts.put(name, Integer.valueOf(next));
        }
    }
}
