idf_component_register(SRCS "main.c" "eingabe.c" "usb.c" "kamera.c" "ton.c" "funk.c" INCLUDE_DIRS "."
    REQUIRES bt nvs_flash esp_driver_uart usb esp_partition esp_rom esp_timer mbedtls
    EMBED_FILES "testbild.jpg" "ziffern.bin")
# tinyusb sucht seine Einstellungen (tusb_config.h) hier
idf_component_get_property(tusb espressif__tinyusb COMPONENT_LIB)
target_include_directories(${tusb} PUBLIC "${CMAKE_CURRENT_LIST_DIR}/tusb")
