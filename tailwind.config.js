/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: { extend: {
    colors: { cobalt:"#185CE5", cobaltDark:"#0045B9", cyan2:"#2BBBF0", ink:"#0B1C30", muted:"#434655", outline2:"#C3C6D7", rail:"#EFF4FF", bg2:"#F8F9FF" },
    fontFamily: { sans:["Segoe UI","Microsoft YaHei","PingFang SC","sans-serif"], mono:["Cascadia Code","Consolas","Source Code Pro","monospace"] },
  }},
  plugins: [],
};
