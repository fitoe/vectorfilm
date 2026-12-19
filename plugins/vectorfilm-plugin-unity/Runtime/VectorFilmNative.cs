using System;
using System.Runtime.InteropServices;

namespace VectorFilm.Unity
{
    /// <summary>
    /// Low-level P/Invoke bindings to native `vectorfilm_ffi` (Windows/macOS/Linux/iOS/Android).
    /// </summary>
    public static class VectorFilmNative
    {
#if UNITY_IOS && !UNITY_EDITOR
        private const string LibName = "__Internal";
#else
        private const string LibName = "vectorfilm_ffi";
#endif
        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr vf_project_create([MarshalAs(UnmanagedType.LPUTF8Str)] string json);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern void vf_project_destroy(IntPtr handle);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr vf_project_evaluate_json(IntPtr handle, float timeSec);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern void vf_string_free(IntPtr ptr);

        public static string EvaluateJson(IntPtr handle, float timeSec)
        {
            if (handle == IntPtr.Zero) return "{}";
            IntPtr ptr = vf_project_evaluate_json(handle, timeSec);
            if (ptr == IntPtr.Zero) return "{}";
            try
            {
                return Marshal.PtrToStringUTF8(ptr) ?? "{}";
            }
            finally
            {
                vf_string_free(ptr);
            }
        }
    }
}
