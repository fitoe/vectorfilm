import { defineComponent, h, ref, watch, onMounted, onBeforeUnmount } from "vue";
import "./index.mjs";

export const VfPlayer = defineComponent({
  name: "VfPlayer",
  props: {
    src: { type: String, required: true },
    controls: { type: Boolean, default: true },
    autoplay: { type: Boolean, default: false },
    loop: { type: Boolean, default: true },
    data: { type: Object, default: null },
    inputs: { type: Object, default: null },
  },
  emits: ["vf-event", "load"],
  setup(props, { emit, expose }) {
    const elRef = ref(null);
    const onVfEvent = (e) => emit("vf-event", e.detail);
    const onLoad = (e) => emit("load", e.detail);

    onMounted(() => {
      const el = elRef.value;
      if (!el) return;
      el.addEventListener("vf-event", onVfEvent);
      el.addEventListener("load", onLoad);
      if (props.data && el.bindData) el.bindData(props.data);
      if (props.inputs && el.setInput) {
        for (const [k, v] of Object.entries(props.inputs)) el.setInput(k, v);
      }
    });

    onBeforeUnmount(() => {
      const el = elRef.value;
      if (!el) return;
      el.removeEventListener("vf-event", onVfEvent);
      el.removeEventListener("load", onLoad);
    });

    watch(() => props.data, (val) => {
      if (val && elRef.value && elRef.value.bindData) elRef.value.bindData(val);
    }, { deep: true });

    watch(() => props.inputs, (val) => {
      if (val && elRef.value && elRef.value.setInput) {
        for (const [k, v] of Object.entries(val)) elRef.value.setInput(k, v);
      }
    }, { deep: true });

    expose({ element: elRef });

    return () =>
      h("vf-player", {
        ref: elRef,
        src: props.src,
        controls: props.controls ? "" : undefined,
        autoplay: props.autoplay ? "" : undefined,
        loop: props.loop ? "" : undefined,
      });
  },
});

export default VfPlayer;
