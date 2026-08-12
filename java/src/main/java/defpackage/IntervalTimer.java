package defpackage;

/* JADX INFO: renamed from: n */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:n.class */
public final class IntervalTimer {
    private boolean firstPollPending;
    private boolean repeating;
    private boolean reportCurrentCount;
    private boolean completed;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private int expirationCount;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private long nextDeadlineMillis;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private long intervalMillis;

    public IntervalTimer(boolean repeating, long intervalMillis) {
        this(repeating, true, intervalMillis);
    }

    public IntervalTimer(boolean repeating, boolean reportCurrentCount, long intervalMillis) {
        this.firstPollPending = true;
        this.repeating = repeating;
        this.intervalMillis = intervalMillis;
        this.reportCurrentCount = reportCurrentCount;
    }

    /**
     * Advances the timer and reports its state: {@code -2} after completion,
     * {@code -1} while waiting, {@code 0} when a one-shot timer expires, and a
     * positive expiration count for a repeating timer.
     */
    public final int poll() {
        if (this.completed) {
            return -2;
        }
        if (this.firstPollPending) {
            this.nextDeadlineMillis = System.currentTimeMillis() + this.intervalMillis;
            this.firstPollPending = false;
        } else if (System.currentTimeMillis() > this.nextDeadlineMillis) {
            if (!this.repeating) {
                this.completed = true;
                return 0;
            }
            this.nextDeadlineMillis = System.currentTimeMillis() + this.intervalMillis;
            int i = this.expirationCount + 1;
            this.expirationCount = i;
            return i;
        }
        if (this.repeating && this.reportCurrentCount) {
            return this.expirationCount;
        }
        return -1;
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public final void reset() {
        this.expirationCount = 0;
        this.firstPollPending = true;
        this.completed = false;
        poll();
    }
}
