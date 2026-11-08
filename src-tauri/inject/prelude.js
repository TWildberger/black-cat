// Shared helpers for the injected scripts. Runs first inside the wrapper.
// `disguise(fake, real)` makes a patched function report the native source
// from Function.prototype.toString, so detection scripts can't trivially
// tell the APIs were hardened.
const nativeToString = Function.prototype.toString;
const disguisedFns = new WeakMap();
function disguise(fake, real) {
  disguisedFns.set(fake, real);
  return fake;
}
Function.prototype.toString = disguise(function toString() {
  return nativeToString.call(disguisedFns.get(this) || this);
}, nativeToString);

function defineGetter(obj, prop, value) {
  if (!obj) return;
  try {
    const desc = Object.getOwnPropertyDescriptor(obj, prop);
    const realGet = desc && desc.get;
    const getter = function () {
      return typeof value === "function" ? value() : value;
    };
    Object.defineProperty(obj, prop, {
      configurable: true,
      enumerable: desc ? desc.enumerable : true,
      get: realGet ? disguise(getter, realGet) : getter,
    });
  } catch (_) {}
}
