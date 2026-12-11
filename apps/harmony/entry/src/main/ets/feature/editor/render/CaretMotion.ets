// The next route starts at the last painted position, never the previous target.
export interface CaretPoint {
  x: number
  y: number
}

export class CaretMotion {
  private from: CaretPoint = { x: 0, y: 0 }
  private target: CaretPoint = { x: 0, y: 0 }
  private shown: CaretPoint = { x: 0, y: 0 }
  private startedMs: number = -1
  private durationMs: number = 0

  get active(): boolean {
    return this.durationMs > 0
  }

  snap(x: number, y: number): CaretPoint {
    this.target = { x: x, y: y }
    this.shown = this.target
    this.durationMs = 0
    return this.shown
  }

  retarget(x: number, y: number, durationMs: number): void {
    if (durationMs <= 0) {
      this.snap(x, y)
    } else if (x !== this.target.x || y !== this.target.y) {
      this.from = this.shown
      this.target = { x: x, y: y }
      this.startedMs = -1
      this.durationMs = durationMs
    }
  }

  sample(frameMs: number): CaretPoint {
    if (!this.active) {
      return this.shown
    }
    if (this.startedMs < 0) {
      this.startedMs = frameMs
    }
    const t: number = Math.max(0, (frameMs - this.startedMs) / this.durationMs)
    if (t >= 1) {
      this.snap(this.target.x, this.target.y)
    } else {
      const remaining: number = 1 - t
      const eased: number = 1 - remaining * remaining * remaining
      this.shown = {
        x: this.from.x + (this.target.x - this.from.x) * eased,
        y: this.from.y + (this.target.y - this.from.y) * eased
      }
    }
    return this.shown
  }
}
