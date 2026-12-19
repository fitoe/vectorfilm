'use strict';

/**
 * @vectorfilm/react-native
 * Thin bridge over native `VectorFilmNativeModule` (backed by `crates/vectorfilm-ffi`)
 * for iOS (Swift/Obj-C++) and Android (JNI/Kotlin).
 */

function getNativeModule() {
  try {
    const rn = require('react-native');
    return rn && rn.NativeModules ? rn.NativeModules.VectorFilmModule || null : null;
  } catch (_) {
    return null;
  }
}

function createController(sceneJson) {
  const nativeMod = getNativeModule();
  let handle = null;
  let playing = true;
  let time = 0;

  if (nativeMod && typeof nativeMod.createProject === 'function') {
    handle = nativeMod.createProject(typeof sceneJson === 'string' ? sceneJson : JSON.stringify(sceneJson));
  }

  return {
    play() { playing = true; },
    pause() { playing = false; },
    seek(sec) { time = Math.max(0, Number(sec) || 0); },
    isPlaying() { return playing; },
    getTime() { return time; },
    evaluateAt(sec) {
      time = sec;
      if (nativeMod && handle != null && typeof nativeMod.evaluateAt === 'function') {
        return JSON.parse(nativeMod.evaluateAt(handle, sec));
      }
      return { time: sec, layers: [] };
    },
    destroy() {
      if (nativeMod && handle != null && typeof nativeMod.destroyProject === 'function') {
        nativeMod.destroyProject(handle);
        handle = null;
      }
    }
  };
}

module.exports = {
  getNativeModule,
  createController
};
