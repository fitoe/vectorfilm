import React, { useEffect, useRef, forwardRef, useImperativeHandle } from "react";
import "./index.mjs";

export const VfPlayer = forwardRef(function VfPlayer(
  { src, controls = true, autoplay = false, loop = true, vars, data, inputs, onEvent, onLoad, className, style },
  ref
) {
  const elRef = useRef(null);
  useImperativeHandle(ref, () => elRef.current, []);

  useEffect(() => {
    const el = elRef.current;
    if (!el) return;
    const handleEvent = (e) => onEvent && onEvent(e.detail, e);
    const handleLoad = (e) => onLoad && onLoad(e.detail, e);
    el.addEventListener("vf-event", handleEvent);
    el.addEventListener("load", handleLoad);
    return () => {
      el.removeEventListener("vf-event", handleEvent);
      el.removeEventListener("load", handleLoad);
    };
  }, [onEvent, onLoad]);

  useEffect(() => {
    const el = elRef.current;
    if (!el || !vars) return;
    for (const [k, v] of Object.entries(vars)) el.setVar(k, v);
  }, [vars]);

  useEffect(() => {
    const el = elRef.current;
    if (!el || !data || typeof el.bindData !== "function") return;
    el.bindData(data);
  }, [data]);

  useEffect(() => {
    const el = elRef.current;
    if (!el || !inputs || typeof el.setInput !== "function") return;
    for (const [k, v] of Object.entries(inputs)) el.setInput(k, v);
  }, [inputs]);

  return React.createElement("vf-player", {
    ref: elRef,
    src,
    controls: controls ? "" : undefined,
    autoplay: autoplay ? "" : undefined,
    loop: loop ? "" : undefined,
    class: className,
    style,
  });
});

export default VfPlayer;
