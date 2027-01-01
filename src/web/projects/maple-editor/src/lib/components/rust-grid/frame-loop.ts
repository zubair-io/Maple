/** Refreshes without a change before the loop sleeps. */
const QUIET_FRAMES = 6;

/** Calls `tick` on every refresh while that changes something, and then
 * sleeps until it is woken. */
export class FrameLoop {
  private frame = 0;
  private timer?: ReturnType<typeof setTimeout>;
  private quiet = 0;
  private last = 0;
  private isStopped = false;

  constructor(private readonly tick: (now: number, seconds: number) => boolean) {}

  wake(): void {
    this.quiet = 0;
    if (this.frame || this.isStopped) return;
    this.last = 0;
    this.frame = requestAnimationFrame(this.run);
  }

  wakeIn(delay: number): void {
    this.timer ??= setTimeout(() => {
      this.timer = undefined;
      this.wake();
    }, delay);
  }

  stop(): void {
    this.isStopped = true;
    cancelAnimationFrame(this.frame);
    clearTimeout(this.timer);
    this.frame = 0;
  }

  private readonly run = (now: number): void => {
    this.frame = requestAnimationFrame(this.run);
    const seconds = this.last ? (now - this.last) / 1000 : 0;
    this.last = now;
    this.quiet = this.tick(now, seconds) ? 0 : this.quiet + 1;
    if (this.quiet < QUIET_FRAMES && !this.isStopped) return;
    cancelAnimationFrame(this.frame);
    this.frame = 0;
  };
}
