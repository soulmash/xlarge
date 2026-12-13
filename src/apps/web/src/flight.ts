// One press while a write is still in flight.
//
// A second click on a button, a form or a wizard used to send a second write.
// A create has no version that would make the second arrival stale, so two
// clicks were two records. The guard belongs to one control: another button
// on the same screen is its own press.

/** Starts `work` unless an earlier call on this guard has not settled.
 *  Answers the promise, or null when this call was the second press. */
export function flightGuard(): <T>(work: () => Promise<T>) => Promise<T> | null {
  let flying = false;
  return function <T>(work: () => Promise<T>): Promise<T> | null {
    if (flying) return null;
    flying = true;
    let pending: Promise<T>;
    try {
      pending = Promise.resolve(work());
    } catch (error) {
      flying = false;
      throw error;
    }
    return pending.finally(() => {
      flying = false;
    });
  };
}
