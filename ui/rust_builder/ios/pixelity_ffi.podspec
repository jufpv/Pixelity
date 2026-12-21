#
# To learn more about a Podspec see http://guides.cocoapods.org/syntax/podspec.html.
# Run `pod lib lint pixelity_ffi.podspec` to validate before publishing.
#
Pod::Spec.new do |s|
  s.name             = 'pixelity_ffi'
  s.version          = '0.0.1'
  s.summary          = 'Pont Rust d\'Pixelity (flutter_rust_bridge).'
  s.description      = <<-DESC
Compile et embarque libpixelity_ffi pour l'application Pixelity sur iOS.
                       DESC
  s.homepage         = 'https://example.com/pixelity'
  s.license          = { :type => 'Proprietary', :text => 'Greffe de build interne à Pixelity.' }
  s.author           = { 'Pixelity' => 'dev@example.com' }

  # This will ensure the source files in Classes/ are included in the native
  # builds of apps using this FFI plugin. Podspec does not support relative
  # paths, so Classes contains a forwarder C file that relatively imports
  # `../src/*` so that the C sources can be shared among all target platforms.
  s.source           = { :path => '.' }
  s.source_files = 'Classes/**/*'
  s.dependency 'Flutter'
  s.platform = :ios, '11.0'

  # Flutter.framework does not contain a i386 slice.
  s.pod_target_xcconfig = { 'DEFINES_MODULE' => 'YES', 'EXCLUDED_ARCHS[sdk=iphonesimulator*]' => 'i386' }
  s.swift_version = '5.0'

  s.script_phase = {
    :name => 'Build Rust library',
    # Premier argument : chemin relatif vers le crate Rust, second : nom de la lib.
    # ui/rust_builder/ios -> racine du dépôt -> core/pixelity-ffi
    :script => 'sh "$PODS_TARGET_SRCROOT/../cargokit/build_pod.sh" ../../../core/pixelity-ffi pixelity_ffi',
    :execution_position => :before_compile,
    :input_files => ['${BUILT_PRODUCTS_DIR}/cargokit_phony'],
    # Let XCode know that the static library referenced in -force_load below is
    # created by this build step.
    :output_files => ["${BUILT_PRODUCTS_DIR}/libpixelity_ffi.a"],
  }
  s.pod_target_xcconfig = {
    'DEFINES_MODULE' => 'YES',
    # Flutter.framework does not contain a i386 slice.
    'EXCLUDED_ARCHS[sdk=iphonesimulator*]' => 'i386',
    'OTHER_LDFLAGS' => '-force_load ${BUILT_PRODUCTS_DIR}/libpixelity_ffi.a',
  }
end
