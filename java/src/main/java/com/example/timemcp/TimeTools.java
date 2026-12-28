package com.example.timemcp;

import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.util.Locale;

import org.springframework.ai.mcp.annotation.McpTool;
import org.springframework.stereotype.Component;

@Component
public class TimeTools {

    private static final DateTimeFormatter FORMAT =
            DateTimeFormatter.ofPattern("dd MMM yyyy, HH:mm:ss", Locale.ENGLISH);

    @McpTool(name = "get_current_datetime",
             description = "Get the current date and time in Chennai, India and New York, USA, formatted as dd MMM yyyy, HH:mm:ss")
    public String getCurrentDateTime() {
        ZonedDateTime chennai = ZonedDateTime.now(ZoneId.of("Asia/Kolkata"));
        ZonedDateTime newYork = chennai.withZoneSameInstant(ZoneId.of("America/New_York"));
        return "Chennai, India: " + chennai.format(FORMAT)
                + "\nNew York, USA: " + newYork.format(FORMAT);
    }
}
