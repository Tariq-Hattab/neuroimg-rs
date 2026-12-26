// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::Surface;
use crate::Result;
use crate::error::failed;
use crate::io::bridge::is_valid_xml_text;

impl Surface {
    /// Checks the geometry, the transforms and the metadata text.
    pub(super) fn validate(&self) -> Result<()> {
        if self.vertices.is_empty() || self.triangles.is_empty() {
            return Err(failed(
                "A GIFTI surface needs at least one vertex and one triangle",
            ));
        }
        if i32::try_from(self.vertices.len()).is_err()
            || i32::try_from(self.triangles.len()).is_err()
        {
            return Err(failed(
                "A GIFTI surface holds at most 2147483647 vertices and \
                 at most 2147483647 triangles",
            ));
        }
        if self.vertices.iter().flatten().any(|v| !v.is_finite()) {
            return Err(failed("A vertex coordinate is not finite"));
        }
        let mut indices = self.triangles.iter().flatten();
        if let Some(index) = indices.find(|&&index| index >= self.vertices.len()) {
            return Err(failed(format!(
                "Triangle index {index} is not below the vertex count {}",
                self.vertices.len()
            )));
        }
        if self.coordinate_systems.iter().any(|system| {
            system.transform.iter().flatten().any(|v| !v.is_finite())
                || !is_valid_xml_text(&system.data_space)
                || !is_valid_xml_text(&system.transformed_space)
        }) || [
            &self.metadata,
            &self.pointset_metadata,
            &self.triangle_metadata,
        ]
        .into_iter()
        .flat_map(|metadata| metadata.iter())
        .any(|(key, value)| !is_valid_xml_text(key) || !is_valid_xml_text(value))
        {
            return Err(failed(
                "GIFTI transforms must be finite, and names and metadata must hold only characters \
                 that XML allows",
            ));
        }
        Ok(())
    }
}
